import 'dart:ffi';

/// Loads the Rust library and runs its loopback exchange. 0 means success.
int probeLink(String libraryPath) => DynamicLibrary.open(libraryPath)
    .lookupFunction<Int32 Function(), int Function()>('sandy_link_probe')();
