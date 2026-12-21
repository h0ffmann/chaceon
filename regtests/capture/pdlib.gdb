# SPDX-License-Identifier: MPL-2.0
# WW3@c0eacbc4, single-rank PDLIB. Capture the physical VA columns at
# the last statement of PDLIB_JACOBI_GAUSS_SEIDEL_BLOCK, before W3SRCE.
set pagination off
set confirm off
set debuginfod enabled off
break w3profsmd_pdlib.F90:6391
python
with open("pdlib.va", "wb") as out:
    def capture():
        va = gdb.parse_and_eval("va")
        first = int(gdb.parse_and_eval("&va(1,1)"))
        dummy = int(gdb.parse_and_eval("&va(1,0)"))
        out.write(gdb.selected_inferior().read_memory(first, va.type.sizeof - (first - dummy)))
    gdb.execute("run")
    while gdb.selected_inferior().pid:
        capture()
        gdb.execute("continue")
end
