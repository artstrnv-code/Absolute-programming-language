using System.Collections.Immutable;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Text.Json;

if (args.Length != 2) {
    Console.Error.WriteLine("usage: MetadataDump input.winmd output.json");
    return 2;
}
using var stream = File.OpenRead(args[0]);
using var pe = new PEReader(stream);
var reader = pe.GetMetadataReader();
var provider = new Names();
var records = new List<object>();
var aliases = new Dictionary<string, string>();
foreach (var handle in reader.TypeDefinitions) {
    var type = reader.GetTypeDefinition(handle);
    var ns = reader.GetString(type.Namespace);
    var fields = type.GetFields().Select(reader.GetFieldDefinition)
        .Where(field => (field.Attributes & FieldAttributes.Static) == 0).ToArray();
    if (fields.Length == 1) {
        aliases[ns + "." + reader.GetString(type.Name)] = fields[0].DecodeSignature(provider, null);
    }
    foreach (var methodHandle in type.GetMethods()) {
        var method = reader.GetMethodDefinition(methodHandle);
        if ((method.Attributes & MethodAttributes.PinvokeImpl) == 0) continue;
        var import = method.GetImport();
        var module = reader.GetModuleReference(import.Module);
        var signature = method.DecodeSignature(provider, null);
        records.Add(new {
            dll = reader.GetString(module.Name),
            name = reader.GetString(method.Name),
            entry = reader.GetString(import.Name),
            ns,
            result = signature.ReturnType,
            parameters = signature.ParameterTypes,
            calling_convention = signature.Header.CallingConvention.ToString(),
        });
    }
}
using var output = File.Create(args[1]);
JsonSerializer.Serialize(output, new { imports = records, aliases }, new JsonSerializerOptions { WriteIndented = true });
Console.WriteLine($"wrote {records.Count} imports to {args[1]}");
return 0;

sealed class Names : ISignatureTypeProvider<string, object?> {
    public string GetArrayType(string elementType, ArrayShape shape) => elementType + "[]";
    public string GetByReferenceType(string elementType) => "&" + elementType;
    public string GetFunctionPointerType(MethodSignature<string> signature) => "fnptr";
    public string GetGenericInstantiation(string genericType, ImmutableArray<string> typeArguments) => "generic:" + genericType;
    public string GetGenericMethodParameter(object? genericContext, int index) => "methodvar:" + index;
    public string GetGenericTypeParameter(object? genericContext, int index) => "typevar:" + index;
    public string GetModifiedType(string modifier, string unmodifiedType, bool isRequired) => unmodifiedType;
    public string GetPinnedType(string elementType) => elementType;
    public string GetPointerType(string elementType) => "*" + elementType;
    public string GetPrimitiveType(PrimitiveTypeCode typeCode) => typeCode.ToString();
    public string GetSZArrayType(string elementType) => elementType + "[]";
    public string GetTypeFromDefinition(MetadataReader reader, TypeDefinitionHandle handle, byte rawTypeKind) {
        var type = reader.GetTypeDefinition(handle);
        return reader.GetString(type.Namespace) + "." + reader.GetString(type.Name);
    }
    public string GetTypeFromReference(MetadataReader reader, TypeReferenceHandle handle, byte rawTypeKind) {
        var type = reader.GetTypeReference(handle);
        return reader.GetString(type.Namespace) + "." + reader.GetString(type.Name);
    }
    public string GetTypeFromSpecification(MetadataReader reader, object? genericContext, TypeSpecificationHandle handle, byte rawTypeKind) => reader.GetTypeSpecification(handle).DecodeSignature(this, genericContext);
}
