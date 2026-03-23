# ch1-T2L1 整体架构总览

本文描述 `tg-rcore-tutorial-ch1-T2L1` 作为一个独立最小内核 crate 的实现结构、执行路径与模块分工。

## 1. 系统定位

`ch1-T2L1` 是一个运行在 RISC-V S 态的 `no_std` 裸机最小内核样例，功能包括：

- 最小启动：手动设置栈指针并跳转到 Rust 入口；
- S-Mode 串口输出：通过 NS16550a MMIO 设备输出字符；
- 关机收口：在完成输出后调用 SBI 关机接口；
- 最小异常处理：`panic` 时以异常状态退出。

该项目强调“教学可读性”和“最小闭环”，目标不是构建完整操作系统，而是演示裸机内核如何在没有标准库的情况下完成基本 I/O。

---

## 2. 目录与模块职责

```text
tg-rcore-tutorial-ch1-T2L1/
├── .cargo/config.toml      # 目标平台与 QEMU runner
├── build.rs                # 生成 linker.ld，定义 M/S 态段布局
├── Cargo.toml              # 包信息与依赖
├── README.md               # 章节说明文档
├── docs/
│   ├── ARCHITECTURE_OVERVIEW.md
│   └── INCREMENTAL_IMPLEMENTATION_REPORT.md
└── src/
    ├── main.rs             # 入口、主函数、panic 处理
    └── lib.rs (crate T2L1) # S-Mode UART MMIO 输出组件
```

其中：
- `ch1-T2L1` 负责“内核入口 + 启动流程 + 最终调用”；
- `tg-rcore-tutorial-T2L1` 负责“串口驱动 + 字符输出抽象”。

---

## 3. 分层架构

```text
应用入口层（src/main.rs）
      │
      ├── 入口 `_start`：设栈并跳转 `rust_main`
      │
      ├── 业务层 `rust_main`
      │        ├── 初始化 UART（`Ns16550aUart::init`）
      │        ├── 通过 MMIO 输出字符串（`put_str`）
      │        └── 调用 `shutdown(false)`
      │
      └── 错误层 `panic_handler`
               └── 调用 `shutdown(true)`

组件库层（tg-rcore-tutorial-T2L1）
      │
      ├── `Console` trait：字符输出抽象
      ├── `Ns16550aUart`：NS16550a 串口 MMIO 实现
      └── `VIRT_UART0`：QEMU virt 平台 UART0 基地址

底层硬件层
      │
      ├── QEMU virt machine
      ├── NS16550a UART MMIO 寄存器
      └── tg-sbi 的 nobios 关机路径
```

---

## 4. 启动与运行流程

### 4.1 构建期

- `build.rs` 在 RISC-V 目标下生成链接脚本；
- 链接脚本安排：
  - M-mode 区域：由 `tg-sbi` 使用；
  - S-mode 区域：本程序 `_start` 与后续代码；
  - `.bss.uninit` 用于分配启动栈。

### 4.2 运行期

1. QEMU 通过 `-bios none -kernel` 载入单一 ELF；
2. M-mode 启动代码完成最低限度初始化；
3. 跳转到 S-mode `_start`；
4. `_start` 将 `sp` 置于静态栈顶；
5. 跳转到 `rust_main`；
6. `rust_main` 初始化 UART，输出 `Hello, world!`；
7. 调用 `shutdown(false)` 正常退出。

---

## 5. 组件库职责

### 5.1 `Console` trait

`Console` 提供统一的字符输出接口：

- `put_char(ch)`：输出单个字符；
- `put_str(s)`：默认实现，逐字节输出字符串。

这使得上层代码只关心“写字符串”，不关心设备寄存器细节。

### 5.2 `Ns16550aUart`

`Ns16550aUart` 是对 QEMU virt 平台 UART0 的最小封装：

- `new(base_addr)`：构造设备对象；
- `init()`：配置 `MCR` 与 `IER`；
- `put_char()`：轮询 `LSR` 的 `THR_EMPTY` 位，等待发送缓冲区可写，再写入 `THR`。

该实现保持了教学代码常见的“最少抽象层数”，便于理解 MMIO 访问模式。

---

## 6. 外部依赖与配置

### 6.1 关键依赖

- `tg-rcore-tutorial-sbi`：提供 `shutdown`；
- `tg-rcore-tutorial-T2L1`：提供 S-Mode UART 驱动与 `Console` 抽象。

### 6.2 `.cargo/config.toml`

- 默认目标：`riscv64gc-unknown-none-elf`；
- runner 使用：
  - `qemu-system-riscv64`
  - `-machine virt`
  - `-nographic`
  - `-bios none`
  - `-kernel <ELF>`

---

## 7. 当前实现边界

为保持教学最小实现，当前未实现：

- 中断驱动 UART；
- 输入路径与回显；
- 缓冲区与异步输出；
- 多设备选择与设备枚举；
- 高级日志系统与格式化打印宏。

---

## 8. 可扩展方向

后续若继续演进，可按以下顺序扩展：

1. 为 UART 增加读取接口与中断处理；
2. 将 `Console` 扩展为更通用的字符设备抽象；
3. 引入格式化输出宏，统一上层打印路径；
4. 将 `VIRT_UART0` 与寄存器偏移整理为更完整的设备定义；
5. 在 `ch1` 的基础上复用该组件到后续章节。
