# The thread namespace is implemented by the host scheduler.
#
# This source module is intentionally empty: declarations such as station,
# thread, go, and the threads::take/put/spawn/join family are lowered by the
# threaded host runtime, not shadowed by APL wrapper functions. Keeping an
# ordinary module here gives projects a stable include and lets portable
# packages ship the same contract as the runtime.
