## Compile AxVisor

```bash
git clone https://github.com/elliott10/axvisor.git -b hky1999/ivc_wip

make ARCH=aarch64 LOG=info VM_CONFIGS=configs/vms/linux-qemu-aarch64.toml:configs/vms/arceos-aarch64.toml GICV3=y NET=y SMP=2 DISK_IMG=configs/vms/ubuntu-22.04-rootfs_ext4.img SECOND_SERIAL=y run

telnet localhost 4321
```

## Test AxVisor IVC

* Compile arceos ivc tester as guest VM 2

```bash
git clone https://github.com/elliott10/arceos.git -b ivc_tester
make ARCH=aarch64 PLATFORM=aarch64-qemu-virt A=examples/ivc_tester defconfig
make ARCH=aarch64 PLATFORM=aarch64-qemu-virt A=examples/ivc_tester build
# You can get the arceos publisher: `examples/ivc_tester/ivc_tester_aarch64-qemu-virt.bin`,
# whose path should be set to `kernel_path` field in `configs/vms/arceos-aarch64.toml`.
```

* Build and install axvisor-driver

```bash
git clone https://github.com/elliott10/axvisor-tools.git -b ivc-20250610

# Build IVC kernel module:
cd axvisor-tools/axvisor-driver/
make CROSS_COMPILE=aarch64-linux-gnu- ARCH=arm64 KDIR=~/hypervisor/linux-5.10.264

# Compile IVC publish and subscribe
cd ../ivc_demos
aarch64-linux-gnu-gcc axivc_publish.c -o axivc_publish
aarch64-linux-gnu-gcc axivc_subscribe.c -o axivc_subscribe

```

See [axvisor-tools](https://github.com/elliott10/axvisor-tools/tree/ivc-20250610) about how to compile it and how to subscribe messages from guest ArceOS's ivc publisher.

----
Refer:
https://github.com/arceos-hypervisor/axvisor/pull/166
