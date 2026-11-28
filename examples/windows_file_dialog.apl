include >> winABS

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["windows_file_dialog.apl requires Windows"][1])
  }

  AVStr filter = "APL source\0*.apl\0All files\0*.*\0"
  VTime opened = winABS.open_file_dialog(0, "Open APL source", filter, "", "apl")
  if std::get(opened, 0) == true {
    out std::get(opened, 1)
  } else if std::get(opened, 2) != 0 {
    out std::join(["Open dialog error: ", std::str(std::get(opened, 2))], "")
  }

  VTime saved = winABS.save_file_dialog(0, "Save APL source", filter, "", "apl")
  if std::get(saved, 0) == true {
    out std::get(saved, 1)
  } else if std::get(saved, 2) != 0 {
    out std::join(["Save dialog error: ", std::str(std::get(saved, 2))], "")
  }
  return 0
}
