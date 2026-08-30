## Compile AxVisor

* build dtb

```bash
dtc -o configs/vms/qemu_gicv3.dtb -O dtb -I dts configs/vms/qemu_gicv3.dts
```

```bash
make ARCH=aarch64 PLATFORM=configs/platforms/aarch64-qemu-virt-hv.toml defconfig
make ARCH=aarch64 PLATFORM=configs/platforms/aarch64-qemu-virt-hv.toml LOG=debug VM_CONFIGS=configs/vms/linux-qemu-aarch64.toml:configs/vms/arceos-aarch64.toml GICV3=y NET=y SMP=2 DISK_IMG=configs/vms/ubuntu-22.04-rootfs_ext4.img SECOND_SERIAL=y run

# Qemu SMP2 run 4 VCPU
make ARCH=aarch64 PLATFORM=configs/platforms/aarch64-qemu-virt-hv.toml VM_CONFIGS=configs/vms/arceos-aarch64-smp.toml GICV3=y NET=y BLK=n LOG=debug SMP=2 run

# Run 2 Linux VM on aarch64 Qemu:
make ARCH=aarch64 PLATFORM=configs/platforms/aarch64-qemu-virt-hv.toml LOG=info VM_CONFIGS=configs/vms/linux-qemu-aarch64.toml:configs/vms/linux-qemu-aarch64-vm2.toml GICV3=y NET=y SMP=2 DISK_IMG=configs/vms/ubuntu-22.04-rootfs_ext4.img SECOND_SERIAL=y run

# 注, arm_vcpu axaddrspace 等crates, 使用4级页表
# 推荐使用 Qemu 10 以上版本

telnet localhost 4321
```

## Test AxVisor IVC

* Compile arceos ivc tester as guest VM 2

repo: https://github.com/arceos-hypervisor/arceos/tree/ivc_tester

```bash
make ARCH=aarch64 A=examples/ivc_tester defconfig
make ARCH=aarch64 A=examples/ivc_tester build
# You can get `examples/ivc_tester/ivc_tester_aarch64-qemu-virt.bin`,
# whose path should be set to `kernel_path` field in `configs/vms/arceos-aarch64.toml`.
```

* Build and install axvisor-driver

```bash
git clone git@github.com:arceos-hypervisor/axvisor-tools.git --branch ivc
```

see its [README](https://github.com/arceos-hypervisor/axvisor-tools/blob/ivc/ivc/kernel_driver/README.md) about how to compile it and how to subscribe messages from guest ArceOS's ivc publisher.

## Precautions

1. Compile the dtb for linux that supports gicv3

```bash
dtc -I dts -O dtb -o qemu_gicv3.dtb configs/vms/qemu_gicv3.dts
```

2. The rootfs of ubuntu has too little content in the base version and cannot be used with insmod and apt, etc. The regular version is not ext4 or fails to start. You can directly download the modified version through this link

```bash
https://cloud.tsinghua.edu.cn/f/3b37f08048534b708050/?dl=1
```

3. When compiling axvisor.ko, ensure that the version of the linux kernel being started is consistent with the version of KDIR here; otherwise, it will fail in insmod axvisor.ko

4. After starting linux, connect to a new port, the password is root

```bash
ssh -p 5555 root@localhost
```
