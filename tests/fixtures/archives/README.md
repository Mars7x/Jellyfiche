The generated multipart fixture contains Jellyfiche test text: `One file reconstructed from two archive parts.\n`. Other fixtures are described below.

- `joined.part1.rar` / `joined.part2.rar`: minimal stored RAR5 volumes, generated from the documented RAR5 header layout; one member spans both volumes, with header and content CRC32 checks. No proprietary compression encoder is included.
- `pax-links.tar.gz`: generated with Python's tarfile PAX writer and gzip; includes a long path, fractional mtime metadata, executable file, hard link and safe parent-relative symbolic link.

`test_read_format_rar.rar` and `test_read_format_rar5_compressed.rar` are libarchive regression fixtures, fetched from https://github.com/libarchive/libarchive/tree/master/libarchive/test on 2026-11-14. Their accompanying `libarchive-rar-LICENSE.txt` and `libarchive-rar5-LICENSE.txt` preserve the test-source notices. Tests check the known text and the 1,200-byte deterministic integer sequence, respectively.
