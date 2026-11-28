AVBool fst = false

func AVStr delg(AVInt arg, AVInt arg2){
AVInt reg = 0
  while(arg >= arg2)(-1){
    reg++
    arg -= arg2
  }
  if arg == 0{
return std::str(reg)
}
List new = [std::str(reg)]
  if fst == false{
    std::add(new, ".")
    fst = true
  }


  std::add(new, delg(arg * 10, arg2))


return std::join(new, "")
}

AVInt std::main() {
  out delg(1, 2 ** 59)
  out "\n"
  out 1.0 / (2.0 ** 59.0)
  return 0
}
