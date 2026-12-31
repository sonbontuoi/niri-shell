import re, sys

pools, buffers, wrong, copies = {}, {}, 0, 0
for line in open(sys.argv[1], errors="replace"):
    if m := re.search(r"create_pool\(wl_shm_pool@(\d+), \d+, (\d+)\)", line):
        pools[m[1]] = int(m[2])
    elif m := re.search(r"wl_shm_pool@(\d+)\.resize\((\d+)\)", line):
        pools[m[1]] = int(m[2])
    elif m := re.search(r"wl_shm_pool@(\d+)\.create_buffer\(wl_buffer@(\d+), \d+, \d+, (\d+), (\d+)", line):
        buffers[m[2]] = (m[1], int(m[3]) * int(m[4]))
    elif m := re.search(r"screencopy_frame_v1@\d+\.copy\(wl_buffer@(\d+)\)", line):
        pool, size = buffers[m[1]]
        copies += 1
        wrong += pools[pool] != size
print(f"{copies} ảnh, {wrong} lệch")
