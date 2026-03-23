//! # 第一章：应用程序与基本执行环境
//!
//! 本章实现了一个最简单的 RISC-V S 态裸机程序，展示操作系统的最小执行环境。
//!
//! ## 关键概念
//!
//! - `#![no_std]`：不使用 Rust 标准库，改用不依赖操作系统的核心库 `core`
//! - `#![no_main]`：不使用标准的 `main` 入口，自定义裸函数 `_start` 作为入口
//! - 裸函数（naked function）：不生成函数序言/尾声，可在无栈环境下执行
//! - SBI（Supervisor Binary Interface）：S 态软件向 M 态固件请求服务的标准接口
//! - MMIO 串口：直接访问 QEMU virt 平台 UART0，实现 S 态字符输出
//!
//! 教程阅读建议：
//!
//! - 先看 `_start`：理解无运行时情况下的最小启动流程；
//! - 再看 `rust_main`：理解最小 I/O 路径（SBI 输出 + 关机）；
//! - 最后看 `panic_handler`：理解 no_std 程序的异常收口方式。

// 不使用标准库，因为裸机环境没有操作系统提供系统调用支持
#![no_std]
// 不使用标准入口，因为裸机环境没有 C runtime 进行初始化
#![no_main]
// RISC-V64 架构下启用严格警告和文档检查
#![cfg_attr(target_arch = "riscv64", deny(warnings, missing_docs))]
// 非 RISC-V64 架构允许死代码（用于 cargo publish --dry-run 在主机上通过编译）
#![cfg_attr(not(target_arch = "riscv64"), allow(dead_code))]

mod uart;
// 引入 T2L1 组件 crate 的串口驱动：通过 MMIO 直接输出字符
use uart::{Console, Ns16550aUart, VIRT_UART0};
use riscv::register::{scause, sstatus, stvec, time};
// 引入 SBI 的关机能力
// 启用 nobios 特性后，tg_sbi 内建了 M-mode 启动代码，无需外部 SBI 固件
use tg_sbi::{set_timer, shutdown};

/// 时钟中断间隔（QEMU virt 下约 12.5MHz，125000 tick 约 10ms）。
const TIMER_INTERVAL: u64 = 500_0000;
/// 定时输出字符的总次数（到达后自动关机，便于实验验证）。
const TIMER_OUTPUT_TIMES: usize = 6;

#[cfg(target_arch = "riscv64")]
core::arch::global_asm!(
    r#"
    .section .text
    .align 2
    .globl __s_trap_entry
__s_trap_entry:
    addi sp, sp, -(30 * 8)
    sd ra,  0 * 8(sp)
    sd gp,  1 * 8(sp)
    sd tp,  2 * 8(sp)
    sd t0,  3 * 8(sp)
    sd t1,  4 * 8(sp)
    sd t2,  5 * 8(sp)
    sd s0,  6 * 8(sp)
    sd s1,  7 * 8(sp)
    sd a0,  8 * 8(sp)
    sd a1,  9 * 8(sp)
    sd a2, 10 * 8(sp)
    sd a3, 11 * 8(sp)
    sd a4, 12 * 8(sp)
    sd a5, 13 * 8(sp)
    sd a6, 14 * 8(sp)
    sd a7, 15 * 8(sp)
    sd s2, 16 * 8(sp)
    sd s3, 17 * 8(sp)
    sd s4, 18 * 8(sp)
    sd s5, 19 * 8(sp)
    sd s6, 20 * 8(sp)
    sd s7, 21 * 8(sp)
    sd s8, 22 * 8(sp)
    sd s9, 23 * 8(sp)
    sd s10,24 * 8(sp)
    sd s11,25 * 8(sp)
    sd t3, 26 * 8(sp)
    sd t4, 27 * 8(sp)
    sd t5, 28 * 8(sp)
    sd t6, 29 * 8(sp)

    call {trap_handler}

    ld ra,  0 * 8(sp)
    ld gp,  1 * 8(sp)
    ld tp,  2 * 8(sp)
    ld t0,  3 * 8(sp)
    ld t1,  4 * 8(sp)
    ld t2,  5 * 8(sp)
    ld s0,  6 * 8(sp)
    ld s1,  7 * 8(sp)
    ld a0,  8 * 8(sp)
    ld a1,  9 * 8(sp)
    ld a2, 10 * 8(sp)
    ld a3, 11 * 8(sp)
    ld a4, 12 * 8(sp)
    ld a5, 13 * 8(sp)
    ld a6, 14 * 8(sp)
    ld a7, 15 * 8(sp)
    ld s2, 16 * 8(sp)
    ld s3, 17 * 8(sp)
    ld s4, 18 * 8(sp)
    ld s5, 19 * 8(sp)
    ld s6, 20 * 8(sp)
    ld s7, 21 * 8(sp)
    ld s8, 22 * 8(sp)
    ld s9, 23 * 8(sp)
    ld s10,24 * 8(sp)
    ld s11,25 * 8(sp)
    ld t3, 26 * 8(sp)
    ld t4, 27 * 8(sp)
    ld t5, 28 * 8(sp)
    ld t6, 29 * 8(sp)
    addi sp, sp, (30 * 8)
    sret
"#,
    trap_handler = sym supervisor_trap_handler,
);

#[cfg(target_arch = "riscv64")]
unsafe extern "C" {
    fn __s_trap_entry();
}

#[cfg(target_arch = "riscv64")]
extern "C" fn supervisor_trap_handler() {
    use scause::{Interrupt, Trap};

    static mut OUTPUT_COUNT: usize = 0;

    match scause::read().cause() {
        Trap::Interrupt(Interrupt::SupervisorTimer) => {
            set_timer(u64::MAX);
            let mut uart = Ns16550aUart::new(VIRT_UART0);
            unsafe {
                uart.put_str("tick\n");
                OUTPUT_COUNT += 1;
                if OUTPUT_COUNT >= TIMER_OUTPUT_TIMES {
                    uart.put_str("[ch1-T2L2] done\n");
                    shutdown(false);
                }
            }
            set_timer(time::read64() + TIMER_INTERVAL);
        }
        Trap::Interrupt(_) => {
            let mut uart = Ns16550aUart::new(VIRT_UART0);
            uart.put_str("[INT] ignored\n");
        }
        Trap::Exception(_) => shutdown(true),
    }
}

/// S 态程序入口点。
///
/// 这是一个裸函数（naked function），放置在 `.text.entry` 段，
/// 链接脚本将其安排在地址 `0x80200000`。
///
/// 裸函数不生成函数序言和尾声，因此可以在没有栈的情况下执行。
/// 它完成两件事：
/// 1. 设置栈指针 `sp`，指向栈顶（栈从高地址向低地址增长）
/// 2. 跳转到 Rust 主函数 `rust_main`
#[cfg(target_arch = "riscv64")]
#[unsafe(naked)]
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.entry")]
unsafe extern "C" fn _start() -> ! {
    // 栈大小：4 KiB
    const STACK_SIZE: usize = 4096;

    // 在 .bss.uninit 段中分配栈空间
    #[unsafe(link_section = ".bss.uninit")]
    static mut STACK: [u8; STACK_SIZE] = [0u8; STACK_SIZE];

    core::arch::naked_asm!(
        "la sp, {stack} + {stack_size}", // 将 sp 设置为栈顶地址
        "j  {main}",                      // 跳转到 rust_main
        stack_size = const STACK_SIZE,
        stack      =   sym STACK,
        main       =   sym rust_main,
    )
}

/// S 态主函数：初始化时钟中断并定时输出字符。
///
/// - 首先初始化 UART 并输出启动提示；
/// - 然后设置 `stvec`、开启 S 态时钟中断并编程下一次定时器；
/// - 后续每次时钟中断都在 trap 处理函数中输出一个字符。
extern "C" fn rust_main() -> ! {
    let mut uart = Ns16550aUart::new(VIRT_UART0);
    uart.init();
    uart.put_str("[ch1-T2L2] timer interrupt demo: ");

    #[cfg(target_arch = "riscv64")]
    unsafe {
        stvec::write(__s_trap_entry as *const () as usize, stvec::TrapMode::Direct);
        riscv::register::sie::set_stimer();
        sstatus::set_sie();
        set_timer(time::read64() + TIMER_INTERVAL);
    }

    loop {
        #[cfg(target_arch = "riscv64")]
        unsafe {
            core::arch::asm!("wfi", options(nomem, nostack));
        }
        #[cfg(not(target_arch = "riscv64"))]
        core::hint::spin_loop();
    }
}

/// panic 处理函数。
///
/// `#![no_std]` 环境下必须自行实现。发生 panic 时以异常状态关机。
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    shutdown(true) // true 表示异常关机
}

/// 非 RISC-V64 架构的占位模块。
///
/// 提供 `main` 等符号，使得在主机平台（如 x86_64）上也能通过编译，
/// 满足 `cargo publish --dry-run` 和 `cargo test` 的需求。
#[cfg(not(target_arch = "riscv64"))]
mod stub {
    /// 主机平台占位入口
    #[unsafe(no_mangle)]
    pub extern "C" fn main() -> i32 {
        0
    }

    /// C 运行时占位
    #[unsafe(no_mangle)]
    pub extern "C" fn __libc_start_main() -> i32 {
        0
    }

    /// Rust 异常处理人格占位
    #[unsafe(no_mangle)]
    pub extern "C" fn rust_eh_personality() {}
}
