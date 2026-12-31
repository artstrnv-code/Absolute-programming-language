# Dictionaries

`dict` stores values in a hash table. Each declared key has its own type and
protection level. A key can have fallback values, selected by the dictionary's
current lock depth.

```apl
AVInt std::main() {
  dict settings {
    AVInt retries = 2 => 3 => 4
    SASVStr token = "hidden"
  }

  out settings[retries]        # 2: a bare name is the text key "retries"
  std::lock(settings)
  out settings[retries]        # 3
  std::unlock(settings)
  out settings[retries]        # 2
  return 0
}
```

Keys are text, integers, or finite floating point numbers. `settings[retries]`
looks up the literal key `"retries"`; `settings[(key)]` evaluates the variable
`key`. Quoted strings and numbers work directly: `settings["retries"]`,
`settings[7]`. List indexing keeps its existing variable index behavior.

`std::keypl(dict, key, value)` changes a key at the current depth or adds a
new key at depth zero. A new key takes its type and protection from the value;
it cannot be created from `NONE`. `std::reserve(dict, key, value)` appends a
fallback to an existing key. `std::lock(dict)` advances one depth and
`std::unlock(dict)` moves back; unlocking at depth zero is an error. Missing
keys and keys without a value at the current depth read as `NONE`. A write at
a depth without a reserved slot is an error, as is adding a key while locked.

`std::lockIt(dict, key)` and `std::unlockIt(dict, key)` change the reserve depth
for only the selected key. The active reserve index is the dictionary-wide
depth plus that key's local depth. The two depths are independent: a global
lock advances every key, while a local lock advances only its key. Unlocking a
key whose local depth is zero is an error; an unknown key is also an error.
Local and global locks may be nested in either order.

```apl
AVInt std::main() {
  dict settings {
    AVInt theme = 1 => 2 => 3
    AVInt retries = 10 => 20 => 30
  }

  std::lockIt(settings, "theme")
  out settings["theme"]   # 2
  std::lock(settings)
  out settings["theme"]   # 3: local depth 1 + global depth 1
  out settings["retries"] # 20: global depth 1
  std::unlock(settings)
  std::unlockIt(settings, "theme")
  return 0
}
```

The type and protection of a declared key apply to every reserve and remain
in force after writing `NONE`. Reading a secret key carries its protection;
`out` rejects it. Other public keys in the same dictionary remain readable.

See [dictionaries.apl](../examples/dictionaries.apl) and
[dictionary_reserves.apl](../examples/dictionary_reserves.apl).
