use alloc::string::ToString;
use alloc::vec::Vec;

use axaddrspace::MappingFlags;
use axvm::config::{
    AxVMConfig, AxVMCrateConfig, PassThroughDeviceConfig, VmMemConfig, VmMemMappingType,
};

use crate::vmm::{VM, images::load_vm_images, vm_list::push_vm};

#[allow(clippy::module_inception)]
pub mod config {
    use alloc::vec::Vec;

    /// Default static VM configs. Used when no VM config is provided.
    #[allow(dead_code)]
    pub fn default_static_vm_configs() -> Vec<&'static str> {
        vec![
            #[cfg(target_arch = "x86_64")]
            core::include_str!("../../configs/vms/nimbos-x86_64.toml"),
            #[cfg(target_arch = "aarch64")]
            core::include_str!("../../configs/vms/nimbos-aarch64.toml"),
            #[cfg(target_arch = "riscv64")]
            core::include_str!("../../configs/vms/nimbos-riscv64.toml"),
        ]
    }

    include!(concat!(env!("OUT_DIR"), "/vm_configs.rs"));
}

pub fn get_vm_dtb(vm_cfg: &AxVMConfig) -> Option<&'static [u8]> {
    let vm_imags = config::get_memory_images()
        .iter()
        .find(|&v| v.id == vm_cfg.id())
        .expect("VM images is missed, Perhaps add `VM_CONFIGS=PATH/CONFIGS/FILE` command.");
    vm_imags.dtb
}

pub fn parse_vm_dtb(vm_cfg: &mut AxVMConfig, dtb: &[u8]) {
    use fdt_parser::{Fdt, Status};

    let fdt = Fdt::from_bytes(dtb)
        .expect("Failed to parse DTB image, perhaps the DTB is invalid or corrupted");

    let mut dram_regions = Vec::new();
    for mem in fdt.memory() {
        for region in mem.regions() {
            if region.size == 0 {
                continue;
            }
            dram_regions.push((region.address as usize, region.size as usize));
        }
    }

    for mem in fdt.memory() {
        for region in mem.regions() {
            // Skip empty regions
            if region.size == 0 {
                continue;
            }
            info!("DTB memory region: {:?}", region);
            vm_cfg.add_memory_region(VmMemConfig {
                gpa: region.address as usize,
                size: region.size as usize,
                flags: (MappingFlags::READ | MappingFlags::WRITE | MappingFlags::EXECUTE).bits(),
                map_type: VmMemMappingType::MapIentical,
            });
        }
    }

    for reserved in fdt.reserved_memory() {
        info!("Find reserved memory: {:?}", reserved.name());
    }

    for mem_reserved in fdt.memory_reservation_block() {
        info!("Find memory reservation block: {:?}", mem_reserved);
    }

    for node in fdt.all_nodes() {
        trace!("DTB node: {:?}", node.name());
        let name = node.name();
        if name.starts_with("memory") {
            // Skip the memory node, as we handle memory regions separately.
            continue;
        }

        if let Some(status) = node.status() {
            if status == Status::Disabled {
                // Skip disabled nodes
                debug!("DTB node: {} is disabled, skipping", name);
                continue;
            }
        }

        // Skip the interrupt controller and ITS, as we will use vGIC and vGITS
        const GIC_PHANDLE: usize = 1;
        if name.starts_with("interrupt-controller")
            || name.starts_with("intc")
            || name.starts_with("its")
            || name.starts_with("msi-controller")
        {
            info!("skipping node {} to use vGIC", name);
            continue;
        }

        // Collect all GIC_SPI interrupts from PCIe interrupt-map if present
        if let Some(int_map) = node.propertys().find(|p| p.name == "interrupt-map") {
            let val = int_map.raw_value();
            debug!("node: {} has interrupt-map property, length {}", name, val.len());
            let cells: Vec<u32> = val
                .chunks_exact(4)
                .map(|chunk| u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                .collect();

            // Standard PCIe on ARM GIC has 8 cells per entry:
            // [child_addr(3), child_irq(1), parent_phandle(1), parent_type(1), parent_irq(1), trigger(1)]
            if cells.len() % 8 == 0 {
                for chunk in cells.chunks_exact(8) {
                    let parent_type = chunk[5];
                    let parent_irq = chunk[6];
                    if parent_type == 0 {
                        // 从 PCIe 节点的 interrupt-map 提取 SPI 3、4、5、6 并加入 vm_cfg.pass_through_spis，保证 PCIe 无论使用 MSI-X 还是降级到 INTx 都能正常响应中断
                        // GIC_SPI
                        debug!("node: {}, found PCIe mapped SPI: 0x{:x}", name, parent_irq);
                        if !vm_cfg.pass_through_spis().contains(&parent_irq) {
                            vm_cfg.add_pass_through_spi(parent_irq);
                        }
                    }
                }
            }
        }

        // Collect all GIC_SPI interrupts and add them to vGIC
        if let Some(interrupts) = node.interrupts() {
            // TODO: skip non-GIC interrupt
            if let Some(parent) = node.interrupt_parent() {
                trace!("node: {}, intr parent: {}", name, parent.node.name());
                if let Some(phandle) = parent.node.phandle() {
                    if phandle.as_usize() != GIC_PHANDLE {
                        warn!(
                            "node: {}, intr parent: {}, phandle: 0x{:x} is not GIC!",
                            name,
                            parent.node.name(),
                            phandle.as_usize()
                        );
                    }
                } else {
                    warn!(
                        "node: {}, intr parent: {} no phandle!",
                        name,
                        parent.node.name(),
                    );
                }
            } else {
                warn!("node: {} no interrupt parent!", name);
            }

            debug!("node: {} interrupts:", name);

            for interrupt in interrupts {
                // <GIC_SPI/GIC_PPI, IRQn, trigger_mode>
                for (k, v) in interrupt.enumerate() {
                    match k {
                        0 => {
                            if v == 0 {
                                debug!("node: {}, GIC_SPI", name);
                            } else {
                                warn!(
                                    "node: {}, intr type: {}, not GIC_SPI, not supported!",
                                    name, v
                                );
                                break;
                            }
                        }
                        1 => {
                            debug!("node: {}, interrupt id: 0x{:x}", name, v);
                            vm_cfg.add_pass_through_spi(v);
                        }
                        2 => {
                            debug!("node: {}, interrupt mode: 0x{:x}", name, v);
                        }
                        _ => {
                            warn!("unknown interrupt property {}:0x{:x}", k, v)
                        }
                    }
                }
            }
        }

        if let Some(regs) = node.reg() {
            for reg in regs {
                if reg.address < 0x1000 {
                    // Skip registers with address less than 0x10000.
                    debug!(
                        "Skipping DTB node {} with register address {:#x} < 0x10000",
                        node.name(),
                        reg.address
                    );
                    continue;
                }

                if let Some(size) = reg.size {
                    let start = reg.address as usize;
                    let end = start + size as usize;
                    if vm_cfg.contains_memory_range(&(start..end)) {
                        debug!(
                            "Skipping DTB node {} with register address {:#x} and size {:#x} as it overlaps with existing memory regions",
                            node.name(),
                            reg.address,
                            size
                        );
                        continue;
                    }

                    let pt_dev = PassThroughDeviceConfig {
                        name: node.name().to_string(),
                        base_gpa: reg.address as _,
                        base_hpa: reg.address as _,
                        length: size as _,
                        irq_id: 0,
                    };
                    debug!("Adding pass through device: {:x?}", pt_dev);
                    vm_cfg.add_pass_through_device(pt_dev);
                }
            }
        }
    }

    vm_cfg.add_pass_through_device(PassThroughDeviceConfig {
        name: "Fake Node".to_string(),
        base_gpa: 0x0,
        base_hpa: 0x0,
        length: 0x20_0000,
        irq_id: 0,
    });
}

pub fn init_guest_vms() {
    let gvm_raw_configs = config::static_vm_configs();

    for raw_cfg_str in gvm_raw_configs {
        let vm_create_config =
            AxVMCrateConfig::from_toml(raw_cfg_str).expect("Failed to resolve VM config");
        let mut vm_config = AxVMConfig::from(vm_create_config.clone());

        // Overlay VM config with the given DTB.
        if let Some(dtb) = get_vm_dtb(&vm_config) {
            parse_vm_dtb(&mut vm_config, dtb);
        } else {
            warn!(
                "VM[{}] DTB not found in memory, skipping...",
                vm_config.id()
            );
        }

        info!("Creating VM[{}] {:?}", vm_config.id(), vm_config.name());

        // Create VM.
        // let vm = VM::new(vm_config).expect("Failed to create VM");
        // %%% temp action!
        let vm = VM::temp_new_with_device_adder(vm_config, |devices| {
            let mock_timer = super::mock::MockTimer::new();
            let mock_timer = alloc::sync::Arc::new(mock_timer);

            // devices.add_mmio_dev(mock_timer.clone());

            // use std::os::arceos::modules::axhal;

            // fn schedule_next(action: impl Fn() + Send + Sync + 'static) {
            //     super::timer::register_timer(axhal::time::monotonic_time_nanos() + 1_000_000_000, move |time| {
            //         info!("Timer fired at {:?}", time);
            //         action();
            //         schedule_next(action);
            //     });
            // }

            // schedule_next(move || {
            //     mock_timer.tick();
            // });
        })
        .expect("Failed to create VM");
        push_vm(vm.clone());

        // Load corresponding images for VM.
        info!("VM[{}] created success, loading images...", vm.id());
        load_vm_images(vm_create_config, vm.clone()).expect("Failed to load VM images");
    }
}
