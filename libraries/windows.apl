# Low-level Win32 imports.
#
# This module stays close to the platform ABI. It declares fixed signatures
# and constants only; temporary strings, structure defaults, and ownership
# helpers belong to `winABS`.

include >> "kernel32.dll"
include >> "user32.dll"
include >> "gdi32.dll"
include >> "comdlg32.dll"

AVInt windows.NULL = 0
AVInt windows.FALSE = 0
AVInt windows.TRUE = 1
AVInt windows.CP_UTF8 = 65001
AVInt windows.MB_ERR_INVALID_CHARS = 8
AVInt windows.IMAGE_ICON = 1
AVInt windows.LR_LOADFROMFILE = 16
AVInt windows.LR_DEFAULTSIZE = 64
AVInt windows.ICON_SMALL = 0
AVInt windows.ICON_BIG = 1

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
AVInt windows.SWP_NOZORDER = 4
AVInt windows.SWP_NOACTIVATE = 16
AVInt windows.WAIT_OBJECT_0 = 0
AVInt windows.WAIT_ABANDONED_0 = 128
AVInt windows.WAIT_TIMEOUT = 258
AVInt windows.WAIT_FAILED = 4294967295
AVInt windows.INFINITE = 4294967295
AVInt windows.ALL_PROCESSOR_GROUPS = 65535
AVInt windows.ERROR_BROKEN_PIPE = 109
AVInt windows.HANDLE_FLAG_INHERIT = 1
AVInt windows.STARTF_USESTDHANDLES = 256
AVInt windows.EXTENDED_STARTUPINFO_PRESENT = 524288
AVInt windows.PROC_THREAD_ATTRIBUTE_HANDLE_LIST = 131074
AVInt windows.QS_ALLINPUT = 1279
AVInt windows.MWMO_INPUTAVAILABLE = 4

AVInt windows.CW_USEDEFAULT = -2147483648
AVInt windows.WS_POPUP = 2147483648
AVInt windows.WS_CHILD = 1073741824
AVInt windows.WS_MINIMIZE = 536870912
AVInt windows.WS_VISIBLE = 268435456
AVInt windows.WS_DISABLED = 134217728
AVInt windows.WS_CLIPSIBLINGS = 67108864
AVInt windows.WS_CLIPCHILDREN = 33554432
AVInt windows.WS_MAXIMIZE = 16777216
AVInt windows.WS_CAPTION = 12582912
AVInt windows.WS_BORDER = 8388608
AVInt windows.WS_DLGFRAME = 4194304
AVInt windows.WS_VSCROLL = 2097152
AVInt windows.WS_HSCROLL = 1048576
AVInt windows.WS_SYSMENU = 524288
AVInt windows.WS_THICKFRAME = 262144
AVInt windows.WS_MINIMIZEBOX = 131072
AVInt windows.WS_MAXIMIZEBOX = 65536
AVInt windows.WS_OVERLAPPEDWINDOW = 13565952
AVInt windows.WS_EX_DLGMODALFRAME = 1
AVInt windows.WS_EX_TOPMOST = 8
AVInt windows.WS_EX_TOOLWINDOW = 128
AVInt windows.WS_EX_WINDOWEDGE = 256
AVInt windows.WS_EX_CLIENTEDGE = 512
AVInt windows.WS_EX_APPWINDOW = 262144

AVInt windows.WM_DESTROY = 2
AVInt windows.WM_SIZE = 5
AVInt windows.WM_COMMAND = 273
AVInt windows.WM_TIMER = 275
AVInt windows.WM_NOTIFY = 78
AVInt windows.WM_PAINT = 15
AVInt windows.WM_GETICON = 127
AVInt windows.WM_SETICON = 128
AVInt windows.WM_CLOSE = 16
AVInt windows.WM_QUIT = 18
AVInt windows.WM_MOUSEMOVE = 512
AVInt windows.WM_LBUTTONDOWN = 513
AVInt windows.WM_LBUTTONUP = 514
AVInt windows.WM_MBUTTONDOWN = 519
AVInt windows.WM_MBUTTONUP = 520
AVInt windows.WM_RBUTTONDOWN = 516
AVInt windows.WM_RBUTTONUP = 517
AVInt windows.WM_MOUSEWHEEL = 522
AVInt windows.WM_MOUSEHWHEEL = 526
AVInt windows.WM_CAPTURECHANGED = 533
AVInt windows.WM_KEYDOWN = 256
AVInt windows.WM_KEYUP = 257
AVInt windows.WM_CHAR = 258
AVInt windows.WM_CUT = 768
AVInt windows.WM_COPY = 769
AVInt windows.WM_PASTE = 770
AVInt windows.WM_CLEAR = 771
AVInt windows.WM_UNDO = 772
AVInt windows.VK_BACK = 8
AVInt windows.VK_TAB = 9
AVInt windows.VK_RETURN = 13
AVInt windows.VK_SHIFT = 16
AVInt windows.VK_CONTROL = 17
AVInt windows.VK_MENU = 18
AVInt windows.VK_ESCAPE = 27
AVInt windows.VK_SPACE = 32
AVInt windows.VK_PRIOR = 33
AVInt windows.VK_NEXT = 34
AVInt windows.VK_END = 35
AVInt windows.VK_HOME = 36
AVInt windows.VK_LEFT = 37
AVInt windows.VK_UP = 38
AVInt windows.VK_RIGHT = 39
AVInt windows.VK_DOWN = 40
AVInt windows.VK_INSERT = 45
AVInt windows.VK_DELETE = 46
AVInt windows.VK_0 = 48
AVInt windows.VK_1 = 49
AVInt windows.VK_2 = 50
AVInt windows.VK_3 = 51
AVInt windows.VK_4 = 52
AVInt windows.VK_5 = 53
AVInt windows.VK_6 = 54
AVInt windows.VK_7 = 55
AVInt windows.VK_8 = 56
AVInt windows.VK_9 = 57
AVInt windows.VK_A = 65
AVInt windows.VK_B = 66
AVInt windows.VK_C = 67
AVInt windows.VK_D = 68
AVInt windows.VK_E = 69
AVInt windows.VK_F = 70
AVInt windows.VK_G = 71
AVInt windows.VK_H = 72
AVInt windows.VK_I = 73
AVInt windows.VK_J = 74
AVInt windows.VK_K = 75
AVInt windows.VK_L = 76
AVInt windows.VK_M = 77
AVInt windows.VK_N = 78
AVInt windows.VK_O = 79
AVInt windows.VK_P = 80
AVInt windows.VK_Q = 81
AVInt windows.VK_R = 82
AVInt windows.VK_S = 83
AVInt windows.VK_T = 84
AVInt windows.VK_U = 85
AVInt windows.VK_V = 86
AVInt windows.VK_W = 87
AVInt windows.VK_X = 88
AVInt windows.VK_Y = 89
AVInt windows.VK_Z = 90
AVInt windows.VK_F1 = 112
AVInt windows.VK_F2 = 113
AVInt windows.VK_F3 = 114
AVInt windows.VK_F4 = 115
AVInt windows.VK_F5 = 116
AVInt windows.VK_F6 = 117
AVInt windows.VK_F7 = 118
AVInt windows.VK_F8 = 119
AVInt windows.VK_F9 = 120
AVInt windows.VK_F10 = 121
AVInt windows.VK_F11 = 122
AVInt windows.VK_F12 = 123
AVInt windows.COLOR_WINDOW = 5
AVInt windows.GWL_STYLE = -16
AVInt windows.GWL_EXSTYLE = -20
AVInt windows.GWLP_ID = -12
AVInt windows.EM_GETSEL = 176
AVInt windows.EM_CANUNDO = 198
AVInt windows.EM_EMPTYUNDOBUFFER = 205
AVInt windows.EM_GETPASSWORDCHAR = 210
AVInt windows.EM_SETSEL = 177
AVInt windows.EM_LINESCROLL = 182
AVInt windows.EM_GETLINECOUNT = 186
AVInt windows.EM_LINEINDEX = 187
AVInt windows.EM_LINELENGTH = 193
AVInt windows.EM_LINEFROMCHAR = 201
AVInt windows.EM_GETFIRSTVISIBLELINE = 206
AVInt windows.EM_REPLACESEL = 194
AVInt windows.EM_GETTEXTEX = 1118
AVInt windows.EM_GETTEXTLENGTHEX = 1119
AVInt windows.EM_GETTEXTRANGE = 1099
AVInt windows.EM_GETEVENTMASK = 1083
AVInt windows.EM_SETEVENTMASK = 1093
AVInt windows.EM_SETCHARFORMAT = 1092
AVInt windows.EM_FINDTEXTEXW = 1148
AVInt windows.EM_REDO = 1108
AVInt windows.EM_CANREDO = 1109
AVInt windows.FR_DOWN = 1
AVInt windows.FR_WHOLEWORD = 2
AVInt windows.FR_MATCHCASE = 4
AVInt windows.ENM_CHANGE = 1
AVInt windows.ENM_UPDATE = 2
AVInt windows.ENM_SCROLL = 4
AVInt windows.ENM_SCROLLEVENTS = 8
AVInt windows.ENM_SELCHANGE = 524288
AVInt windows.EN_SELCHANGE = 1794
AVInt windows.GT_USECRLF = 1
AVInt windows.GTL_USECRLF = 1
AVInt windows.CP_UNICODE = 1200
AVInt windows.SCF_SELECTION = 1
AVInt windows.CFM_BOLD = 1
AVInt windows.CFE_BOLD = 1
AVInt windows.CFM_ITALIC = 2
AVInt windows.CFE_ITALIC = 2
AVInt windows.CFM_UNDERLINE = 4
AVInt windows.CFE_UNDERLINE = 4
AVInt windows.CFM_COLOR = 1073741824
AVInt windows.CFM_BACKCOLOR = 67108864
AVInt windows.CFM_FACE = 536870912
AVInt windows.CFM_SIZE = 2147483648
AVInt windows.MF_STRING = 0
AVInt windows.MF_BYCOMMAND = 0
AVInt windows.MF_ENABLED = 0
AVInt windows.MF_GRAYED = 1
AVInt windows.MF_CHECKED = 8
AVInt windows.MF_UNCHECKED = 0
AVInt windows.MF_SEPARATOR = 2048
AVInt windows.FVIRTKEY = 1
AVInt windows.FNOINVERT = 2
AVInt windows.FSHIFT = 4
AVInt windows.FCONTROL = 8
AVInt windows.FALT = 16
AVInt windows.OFN_OVERWRITEPROMPT = 2
AVInt windows.OFN_NOCHANGEDIR = 8
AVInt windows.OFN_PATHMUSTEXIST = 2048
AVInt windows.OFN_FILEMUSTEXIST = 4096
AVInt windows.OFN_EXPLORER = 524288
AVInt windows.SRCCOPY = 13369376
AVInt windows.PATCOPY = 15728673
AVInt windows.CLR_INVALID = 4294967295
AVInt windows.TRANSPARENT = 1
AVInt windows.PS_SOLID = 0

# Runtime-owned callback kinds. WNDPROC_DEFAULT queues each message while
# preserving DefWindowProcW's synchronous Win32 behavior.
AVStr windows.CALLBACK_WNDPROC = "WNDPROC"
AVStr windows.CALLBACK_WNDPROC_DEFAULT = "WNDPROC_DEFAULT"
AVStr windows.CALLBACK_ENUM_WINDOWS = "ENUM_WINDOWS"
AVStr windows.CALLBACK_TIMER = "TIMER"
AVStr windows.CALLBACK_THREAD = "THREAD"

# Kernel32 process, module, and timing surface.
DLLfunc U32 kernel32::GetLastError()
DLLfunc Bool kernel32::CreateDirectoryW(Ptr path, Ptr security_attributes)
DLLfunc Bool kernel32::CopyFileW(Ptr source, Ptr destination, Bool fail_if_exists)
DLLfunc U32 kernel32::GetCurrentProcessId()
DLLfunc U32 kernel32::GetCurrentThreadId()
DLLfunc U32 kernel32::GetActiveProcessorCount(U16 group_number)
DLLfunc I32 kernel32::MultiByteToWideChar(U32 code_page, U32 flags, Ptr source, I32 source_length, Ptr destination, I32 capacity)
DLLfunc U64 kernel32::GetTickCount64()
DLLfunc Void kernel32::Sleep(U32 milliseconds)
DLLfunc Ptr kernel32::CreateThread(Ptr security_attributes, Size stack_size, Ptr start_address, Ptr parameter, U32 creation_flags, Ptr thread_id)
DLLfunc Bool kernel32::GetExitCodeThread(Ptr thread_handle, Ptr exit_code)
DLLfunc Ptr kernel32::CreateEventW(Ptr security_attributes, Bool manual_reset, Bool initial_state, Ptr name)
DLLfunc Bool kernel32::SetEvent(Ptr event)
DLLfunc Bool kernel32::ResetEvent(Ptr event)
DLLfunc Ptr kernel32::GetModuleHandleW(Ptr module_name)
DLLfunc Ptr kernel32::LoadLibraryW(Ptr file_name)
DLLfunc Bool kernel32::FreeLibrary(Ptr module)
DLLfunc Bool kernel32::CloseHandle(Ptr handle)
DLLfunc Bool kernel32::SetHandleInformation(Ptr handle, U32 mask, U32 flags)
DLLfunc Bool kernel32::CreatePipe(Ptr read_pipe, Ptr write_pipe, Ptr security_attributes, U32 size)
DLLfunc Bool kernel32::ReadFile(Ptr handle, Ptr buffer, U32 count, Ptr bytes_read, Ptr overlapped)
DLLfunc Bool kernel32::WriteFile(Ptr handle, Ptr buffer, U32 count, Ptr bytes_written, Ptr overlapped)
DLLfunc Bool kernel32::PeekNamedPipe(Ptr handle, Ptr buffer, U32 size, Ptr bytes_read, Ptr available, Ptr remaining)
DLLfunc Bool kernel32::InitializeProcThreadAttributeList(Ptr attributes, U32 count, U32 flags, Ptr size)
DLLfunc Bool kernel32::UpdateProcThreadAttribute(Ptr attributes, U32 flags, U64 attribute, Ptr value, U64 size, Ptr previous, Ptr previous_size)
DLLfunc Void kernel32::DeleteProcThreadAttributeList(Ptr attributes)
DLLfunc Bool kernel32::CreateProcessW(Ptr application_name, Ptr command_line, Ptr process_attributes, Ptr thread_attributes, Bool inherit_handles, U32 creation_flags, Ptr environment, Ptr current_directory, Ptr startup_info, Ptr process_info)
DLLfunc U32 kernel32::WaitForSingleObject(Ptr handle, U32 milliseconds)
DLLfunc U32 kernel32::WaitForMultipleObjects(U32 count, Ptr handles, Bool wait_all, U32 milliseconds)
DLLfunc Bool kernel32::GetExitCodeProcess(Ptr process, Ptr exit_code)
DLLfunc Void kernel32::ExitProcess(U32 code)

# User32 window/message calls. String values are UTF-16 pointers; caller-owned
# buffers and callback/structure-heavy creation are intentionally explicit.
DLLfunc I32 user32::MessageBoxW(Ptr owner, Ptr text, Ptr caption, U32 kind)
DLLfunc Ptr user32::CreateWindowExW(U32 extended_style, Ptr class_name, Ptr window_name, U32 style, I32 x, I32 y, I32 width, I32 height, Ptr parent, Ptr menu, Ptr instance, Ptr parameter)
DLLfunc U16 user32::RegisterClassExW(Ptr window_class)
DLLfunc Bool user32::UnregisterClassW(Ptr class_name, Ptr instance)
DLLfunc Bool user32::ShowWindow(Ptr window, I32 command)
DLLfunc Bool user32::UpdateWindow(Ptr window)
DLLfunc Bool user32::DestroyWindow(Ptr window)
DLLfunc Ptr user32::LoadImageW(Ptr instance, Ptr name, U32 kind, I32 width, I32 height, U32 flags)
DLLfunc Bool user32::DestroyIcon(Ptr icon)
DLLfunc Bool user32::IsWindow(Ptr window)
DLLfunc Bool user32::IsWindowVisible(Ptr window)
DLLfunc Bool user32::EnableWindow(Ptr window, Bool enabled)
DLLfunc Bool user32::IsWindowEnabled(Ptr window)
DLLfunc Ptr user32::SetFocus(Ptr window)
DLLfunc Ptr user32::GetFocus()
DLLfunc Ptr user32::SetCapture(Ptr window)
DLLfunc Ptr user32::GetCapture()
DLLfunc Bool user32::ReleaseCapture()
DLLfunc Bool user32::GetClientRect(Ptr window, Ptr rectangle)
DLLfunc Bool user32::GetWindowRect(Ptr window, Ptr rectangle)
DLLfunc Bool user32::ScreenToClient(Ptr window, Ptr point)
DLLfunc Bool user32::InvalidateRect(Ptr window, Ptr rectangle, Bool erase_background)
DLLfunc Bool user32::SetWindowPos(Ptr window, Ptr insert_after, I32 x, I32 y, I32 width, I32 height, U32 flags)
DLLfunc Bool user32::PostMessageW(Ptr window, U32 message, U64 wparam, I64 lparam)
DLLfunc U64 user32::SetTimer(Ptr window, U64 identifier, U32 milliseconds, Ptr callback)
DLLfunc Bool user32::KillTimer(Ptr window, U64 identifier)
DLLfunc Ptr user32::CreateMenu()
DLLfunc Bool user32::AppendMenuW(Ptr menu, U32 flags, U64 item, Ptr text)
DLLfunc Bool user32::IsMenu(Ptr menu)
DLLfunc Bool user32::SetMenu(Ptr window, Ptr menu)
DLLfunc Bool user32::DrawMenuBar(Ptr window)
DLLfunc U32 user32::EnableMenuItem(Ptr menu, U32 item, U32 flags)
DLLfunc U32 user32::CheckMenuItem(Ptr menu, U32 item, U32 flags)
DLLfunc Bool user32::DestroyMenu(Ptr menu)
DLLfunc Ptr user32::CreateAcceleratorTableW(Ptr accelerators, I32 count)
DLLfunc Bool user32::DestroyAcceleratorTable(Ptr accelerators)
DLLfunc I32 user32::TranslateAcceleratorW(Ptr window, Ptr accelerators, Ptr message)
DLLfunc Bool comdlg32::GetOpenFileNameW(Ptr open_filename)
DLLfunc Bool comdlg32::GetSaveFileNameW(Ptr open_filename)
DLLfunc U32 comdlg32::CommDlgExtendedError()
DLLfunc Bool user32::SetWindowTextW(Ptr window, Ptr text)
DLLfunc I32 user32::GetWindowTextLengthW(Ptr window)
DLLfunc I32 user32::GetWindowTextW(Ptr window, Ptr text, I32 maximum)
DLLfunc I64 user32::GetWindowLongPtrW(Ptr window, I32 index)
DLLfunc I64 user32::SetWindowLongPtrW(Ptr window, I32 index, I64 value)
DLLfunc I64 user32::SendMessageW(Ptr window, U32 message, U64 wparam, I64 lparam)
DLLfunc Void user32::PostQuitMessage(I32 code)
DLLfunc I64 user32::DefWindowProcW(Ptr window, U32 message, U64 wparam, I64 lparam)
DLLfunc I32 user32::GetMessageW(Ptr message, Ptr window, U32 minimum, U32 maximum)
DLLfunc Bool user32::PeekMessageW(Ptr message, Ptr window, U32 minimum, U32 maximum, U32 remove)
DLLfunc U32 user32::MsgWaitForMultipleObjectsEx(U32 count, Ptr handles, U32 milliseconds, U32 wake_mask, U32 flags)
DLLfunc Bool user32::TranslateMessage(Ptr message)
DLLfunc I64 user32::DispatchMessageW(Ptr message)
DLLfunc Ptr user32::GetDC(Ptr window)
DLLfunc I32 user32::ReleaseDC(Ptr window, Ptr device_context)

# A small GDI subset for the first explicit backbuffer experiment.
DLLfunc Ptr gdi32::CreateCompatibleDC(Ptr device_context)
DLLfunc Bool gdi32::DeleteDC(Ptr device_context)
DLLfunc Ptr gdi32::CreateCompatibleBitmap(Ptr device_context, I32 width, I32 height)
DLLfunc Ptr gdi32::CreateSolidBrush(U32 color)
DLLfunc Ptr gdi32::CreatePen(I32 style, I32 width, U32 color)
DLLfunc Ptr gdi32::SelectObject(Ptr device_context, Ptr object)
DLLfunc Bool gdi32::DeleteObject(Ptr object)
DLLfunc Bool gdi32::BitBlt(Ptr destination, I32 x, I32 y, I32 width, I32 height, Ptr source, I32 source_x, I32 source_y, U32 raster_operation)
DLLfunc Bool gdi32::PatBlt(Ptr device_context, I32 x, I32 y, I32 width, I32 height, U32 raster_operation)
DLLfunc Bool gdi32::Ellipse(Ptr device_context, I32 left, I32 top, I32 right, I32 bottom)
DLLfunc Bool gdi32::Polygon(Ptr device_context, Ptr points, I32 point_count)
DLLfunc U32 gdi32::SetPixel(Ptr device_context, I32 x, I32 y, U32 color)
DLLfunc U32 gdi32::GetPixel(Ptr device_context, I32 x, I32 y)
DLLfunc U32 gdi32::SetTextColor(Ptr device_context, U32 color)
DLLfunc I32 gdi32::SetBkMode(Ptr device_context, I32 mode)
DLLfunc Bool gdi32::TextOutW(Ptr device_context, I32 x, I32 y, Ptr text, I32 character_count)
DLLfunc Bool gdi32::MoveToEx(Ptr device_context, I32 x, I32 y, Ptr previous_point)
DLLfunc Bool gdi32::LineTo(Ptr device_context, I32 x, I32 y)

# Retires an opaque Win32 handle after the API which owns it has released the
# underlying OS resource. This changes only APL's capability table; it never
# calls a Win32 destructor by itself.
func AVBool windows.retire(anys VTime handle) {
  return std::windows_retire_handle(handle)
}

# A Win32 out-parameter may write an opaque HANDLE into caller-owned memory.
# Adopt that nonzero value before passing it to a DLLfunc Ptr parameter.
func anys VTime windows.adopt_handle(AVInt raw) {
  return std::windows_adopt_handle(raw)
}

func anys VTime windows.create_callback(AVStr kind, AVInt result) {
  return std::windows_create_callback(kind, result)
}

func anys VTime windows.next_callback(anys VTime callback) {
  return std::windows_next_callback(callback)
}

func AVBool windows.destroy_callback(anys VTime callback) {
  return std::windows_destroy_callback(callback)
}

func AVBool windows.available() {
  return std::windows_available()
}

func anys VTime windows.run_process(AVStr program, List arguments, AVStr initial_input, AVStr working_directory) {
  return std::windows_run_process(program, arguments, initial_input, working_directory)
}

func AVInt windows.start_process(AVStr program, List arguments, AVStr initial_input, AVStr working_directory) {
  return std::windows_start_process(program, arguments, initial_input, working_directory)
}

func anys VTime windows.poll_process(AVInt process) {
  return std::windows_poll_process(process)
}

func anys VTime windows.wait_process(AVInt process) {
  return std::windows_wait_process(process)
}

func anys VTime windows.terminate_process(AVInt process) {
  return std::windows_terminate_process(process)
}

func AVInt windows.start_interactive_process(AVStr program, List arguments, AVStr working_directory) {
  return std::windows_start_interactive_process(program, arguments, working_directory)
}

func AVBool windows.write_process_stdin(AVInt process, AVStr text) {
  return std::windows_write_process_stdin(process, text)
}

func AVBool windows.close_process_stdin(AVInt process) {
  return std::windows_close_process_stdin(process)
}
