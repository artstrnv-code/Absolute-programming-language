# Low-level Win32 imports.
#
# This module stays close to the platform ABI. It declares fixed signatures
# and constants only; temporary strings, structure defaults, and ownership
# helpers belong to `winABS`.

include >> "kernel32.dll"
include >> "user32.dll"
include >> "gdi32.dll"

AVInt windows.NULL = 0
AVInt windows.FALSE = 0
AVInt windows.TRUE = 1

AVInt windows.MB_OK = 0
AVInt windows.MB_OKCANCEL = 1
AVInt windows.MB_ABORTRETRYIGNORE = 2
AVInt windows.MB_YESNOCANCEL = 3
AVInt windows.MB_YESNO = 4
AVInt windows.MB_RETRYCANCEL = 5
AVInt windows.MB_ICONERROR = 16
AVInt windows.MB_ICONQUESTION = 32
AVInt windows.MB_ICONWARNING = 48
AVInt windows.MB_ICONINFORMATION = 64

AVInt windows.IDOK = 1
AVInt windows.IDCANCEL = 2
AVInt windows.IDABORT = 3
AVInt windows.IDRETRY = 4
AVInt windows.IDIGNORE = 5
AVInt windows.IDYES = 6
AVInt windows.IDNO = 7

AVInt windows.SW_HIDE = 0
AVInt windows.SW_SHOWNORMAL = 1
AVInt windows.SW_SHOW = 5

AVInt windows.CW_USEDEFAULT = -2147483648
AVInt windows.WS_OVERLAPPEDWINDOW = 13565952

AVInt windows.WM_DESTROY = 2
AVInt windows.WM_PAINT = 15
AVInt windows.WM_CLOSE = 16
AVInt windows.WM_QUIT = 18
AVInt windows.SRCCOPY = 13369376
AVInt windows.PATCOPY = 15728673

# Kernel32 process, module, and timing surface.
DLLfunc U32 kernel32::GetLastError()
DLLfunc U32 kernel32::GetCurrentProcessId()
DLLfunc U64 kernel32::GetTickCount64()
DLLfunc Void kernel32::Sleep(U32 milliseconds)
DLLfunc Ptr kernel32::GetModuleHandleW(Ptr module_name)
DLLfunc Ptr kernel32::LoadLibraryW(Ptr file_name)
DLLfunc Bool kernel32::FreeLibrary(Ptr module)
DLLfunc Bool kernel32::CloseHandle(Ptr handle)
DLLfunc Void kernel32::ExitProcess(U32 code)

# User32 window/message calls. String values are UTF-16 pointers; caller-owned
# buffers and callback/structure-heavy creation are intentionally explicit.
DLLfunc I32 user32::MessageBoxW(Ptr owner, Ptr text, Ptr caption, U32 kind)
DLLfunc Ptr user32::CreateWindowExW(U32 extended_style, Ptr class_name, Ptr window_name, U32 style, I32 x, I32 y, I32 width, I32 height, Ptr parent, Ptr menu, Ptr instance, Ptr parameter)
DLLfunc Bool user32::ShowWindow(Ptr window, I32 command)
DLLfunc Bool user32::UpdateWindow(Ptr window)
DLLfunc Bool user32::DestroyWindow(Ptr window)
DLLfunc Bool user32::IsWindow(Ptr window)
DLLfunc Void user32::PostQuitMessage(I32 code)
DLLfunc I64 user32::DefWindowProcW(Ptr window, U32 message, U64 wparam, I64 lparam)
DLLfunc I32 user32::GetMessageW(Ptr message, Ptr window, U32 minimum, U32 maximum)
DLLfunc Bool user32::TranslateMessage(Ptr message)
DLLfunc I64 user32::DispatchMessageW(Ptr message)
DLLfunc Ptr user32::GetDC(Ptr window)
DLLfunc I32 user32::ReleaseDC(Ptr window, Ptr device_context)

# A small GDI subset for the first explicit backbuffer experiment.
DLLfunc Ptr gdi32::CreateCompatibleDC(Ptr device_context)
DLLfunc Bool gdi32::DeleteDC(Ptr device_context)
DLLfunc Ptr gdi32::CreateCompatibleBitmap(Ptr device_context, I32 width, I32 height)
DLLfunc Ptr gdi32::CreateSolidBrush(U32 color)
DLLfunc Ptr gdi32::SelectObject(Ptr device_context, Ptr object)
DLLfunc Bool gdi32::DeleteObject(Ptr object)
DLLfunc Bool gdi32::BitBlt(Ptr destination, I32 x, I32 y, I32 width, I32 height, Ptr source, I32 source_x, I32 source_y, U32 raster_operation)
DLLfunc Bool gdi32::PatBlt(Ptr device_context, I32 x, I32 y, I32 width, I32 height, U32 raster_operation)
DLLfunc U32 gdi32::SetPixel(Ptr device_context, I32 x, I32 y, U32 color)

# Retires an opaque Win32 handle after the API which owns it has released the
# underlying OS resource. This changes only APL's capability table; it never
# calls a Win32 destructor by itself.
func AVBool windows.retire(anys VTime handle) {
  return std::windows_retire_handle(handle)
}
