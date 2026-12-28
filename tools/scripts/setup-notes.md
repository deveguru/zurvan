w64devkit has no libgcc_eh.a (its content is inside libgcc.a). Rust asks for it, so an empty archive was added next to libgcc.a:
    ar crs "$(dirname "$(gcc -print-libgcc-file-name)")/libgcc_eh.a"
