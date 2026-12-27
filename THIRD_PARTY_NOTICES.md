# Third-Party Notices

The supply-link core library is licensed under the Apache License 2.0; see `LICENSE`. It also
contains the following material, which has a different license.

## Public Suffix List
* **File:** `data/public_suffix_list.dat`. It is embedded in the compiled library.
* **License:** Mozilla Public License 2.0, which is available at
  <https://mozilla.org/MPL/2.0/>
* **Source:** <https://publicsuffix.org/list/public_suffix_list.dat>, maintained at
  <https://github.com/publicsuffix/list>. The start of the file gives its exact version.
* **Changes:** None

The source form of this file is in the library's repository, at
<https://github.com/mgrand/supplylink-core/tree/main/data>. You may use it under the terms of
the Mozilla Public License 2.0.

## Other Packages
The library also uses other Rust packages, which `Cargo.toml` and `Cargo.lock` list. They are
not part of this repository and have their own licenses. Software that is distributed in
compiled form contains them, and must include the notices that their licenses require.
