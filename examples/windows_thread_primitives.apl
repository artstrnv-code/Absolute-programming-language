include >> windows
include >> raw_memory

# A raw Win32 smoke test. THREAD callbacks queue their arguments; they do not
# run APL code on the native worker thread.
AVInt std::main() {
  out kernel32::GetActiveProcessorCount(windows.ALL_PROCESSOR_GROUPS) > 0
  out "\n"
  out kernel32::GetCurrentThreadId() > 0
  out "\n"

  VTime event = kernel32::CreateEventW(0, true, false, 0)
  if event == 0 {
    return(ERR=["CreateEventW failed"][1])
  }
  out kernel32::WaitForSingleObject(event, 0) == windows.WAIT_TIMEOUT
  out "\n"
  out kernel32::SetEvent(event)
  out "\n"
  out kernel32::WaitForSingleObject(event, 0) == windows.WAIT_OBJECT_0
  out "\n"
  VTime handle_array = memory::malloc(8)
  memory::write_le(handle_array, 0, memory::where(event, 0), 8)
  out kernel32::WaitForMultipleObjects(1, handle_array, false, 0) == windows.WAIT_OBJECT_0
  out "\n"
  memory::mark(handle_array)
  memory::free()
  out kernel32::ResetEvent(event)
  out "\n"
  out kernel32::WaitForSingleObject(event, 0) == windows.WAIT_TIMEOUT
  out "\n"

  VTime callback = windows::create_callback(windows.CALLBACK_THREAD, 7)
  if callback == NONE {
    return(ERR=["THREAD callback allocation failed"][2])
  }
  VTime worker = kernel32::CreateThread(0, 0, callback, 0, 0, 0)
  if worker == 0 {
    return(ERR=["CreateThread failed"][3])
  }
  out kernel32::WaitForSingleObject(worker, 5000) == windows.WAIT_OBJECT_0
  out "\n"

  VTime result_slot = memory::malloc(4)
  out kernel32::GetExitCodeThread(worker, result_slot)
  out "\n"
  AVBytes result = memory::read(result_slot, 0, 4)
  out std::int(result[0]) == 7
  out "\n"
  memory::mark(result_slot)
  memory::free()

  VTime callback_args = windows::next_callback(callback)
  out (std::len(callback_args) == 1) and (callback_args[0] == 0)
  out "\n"
  out kernel32::CloseHandle(worker)
  out "\n"
  out windows::retire(worker)
  out "\n"
  out windows::destroy_callback(callback)
  out "\n"
  out kernel32::CloseHandle(event)
  out "\n"
  out windows::retire(event)
  out "\n"
  return 0
}
