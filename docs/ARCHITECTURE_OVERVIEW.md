# ch1-T2L2 整体架构总览

本文描述 `tg-rcore-tutorial-ch1-T2L2` 作为一个独立最小内核 crate 的实现结构、执行路径与模块分工。

## 1. 系统定位

`ch1-T2L2` 是一个运行在 RISC-V S 态的 `no_std` 裸机最小内核样例，功能包括：

- 最小启动：手动设置栈指针并跳转到 Rust 入口；
- S-Mode 串口输出：通过 NS16550a MMIO 设备输出启动提示；
- 时钟中断：通过 `set_timer` 周期性触发 timer interrupt，并定时输出字符；
- 关机收口：在输出若干次后调用 SBI 关机接口；
- 最小异常处理：`panic` 时以异常状态退出。

该项目强调“教学可读性”和“最小闭环”，目标不是构建完整操作系统，而是演示裸机内核如何同时完成串口输出、定时中断与 trap 返回。

---

## 2. 目录与模块职责

```text
tg-rcore-tutorial-ch1-T2L2/
├── .cargo/config.toml      # 目标平台与 QEMU runner
├── build.rs                # 生成 linker.ld，定义 M/S 态段布局
├── Cargo.toml              # 包信息与依赖
├── README.md               # 章节说明文档
├── docs/
│   ├── ARCHITECTURE_OVERVIEW.md
│   └── INCREMENTAL_IMPLEMENTATION_REPORT.md
└── src/
    ├── main.rs             # 入口、trap 向量、定时输出、panic 处理
    └── uart.rs             # S-Mode UART MMIO 输出组件
```

其中：
- `ch1-T2L2` 负责“内核入口 + 时钟中断编排 + 最终调用”；
- `uart.rs` 负责“串口驱动 + 字符输出抽象”。

---

## 3. 分层架构

```text
应用入口层（src/main.rs）
      │
      ├── 入口 `_start`：设栈并跳转 `rust_main`
      │
      ├── 业务层 `rust_main`
      │        ├── 初始化 UART（`Ns16550aUart::init`）
      │        ├── 设置 `stvec` 指向 S 态 trap 入口
      │        ├── 打开 `sie.stimer` 与 `sstatus.sie`
      │        ├── 通过 `set_timer` 安排下一次中断
      │        └── 使用 `wfi` 等待中断
      │
      └── 错误层 `panic_handler`
               └── 调用 `shutdown(true)`

S 态 trap 层（`__s_trap_entry` + `supervisor_trap_handler`）
      │
      ├── 保存/恢复通用寄存器
      ├── 读取 `scause`
      ├── 匹配 `SupervisorTimer` / `UserTimer`
      ├── 定时输出 `tick`
      └── 重新编程下一次 timer

M 态 SBI 层（`tg-rcore-tutorial-sbi`）
      │
      ├── 接收 S 态 `ecall`
      ├── 处理 `set_timer` 请求
      ├── 将 machine timer interrupt 转发为 `STIP`
      └── 处理 `shutdown`

组件库层（`uart.rs`）
      │
      ├── `Console` trait：字符输出抽象
      ├── `Ns16550aUart`：NS16550a 串口 MMIO 实现
      └── `VIRT_UART0`：QEMU virt 平台 UART0 基地址

底层硬件层
      │
      ├── QEMU virt machine
      ├── NS16550a UART MMIO 寄存器
      └── CLINT / timer 相关中断链路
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
6. `rust_main` 初始化 UART，设置 trap 向量与 timer；
7. S 态通过 `wfi` 等待定时器中断；
8. 中断到来后进入 `stvec`，输出 `tick`，并安排下一次 timer；
9. 输出若干次后调用 `shutdown(false)` 正常退出。

---

## 5. 组件与 trap 职责

### 5.1 `Console` trait

`Console` 提供统一的字符输出接口：

- `put_char(ch)`：输出单个字符；
- `put_str(s)`：默认实现，逐字节输出字符串。

这使得 trap handler 和 `rust_main` 只关心“写字符串”，不关心设备寄存器细节。

### 5.2 `Ns16550aUart`

`Ns16550aUart` 是对 QEMU virt 平台 UART0 的最小封装：

- `new(base_addr)`：构造设备对象；
- `init()`：配置 `MCR` 与 `IER`；
- `put_char()`：轮询 `LSR` 的 `THR_EMPTY` 位，等待发送缓冲区可写，再写入 `THR`。

### 5.3 S 态 trap 入口

`__s_trap_entry` 负责：

- 手工保存寄存器；
- 调用 `supervisor_trap_handler()`；
- 恢复寄存器；
- 执行 `sret` 返回到被打断的 S 态上下文。

这是本章和 T2L1 的最大差异：T2L1 只有“输出 + 关机”，T2L2 还包含“中断入口 + 返回”。

### 5.4 M 态 timer 转发

`tg-sbi` 的 M 态入口负责把 machine timer interrupt 转成 S 态可见的 `STIP`：

- M 态接收底层 timer interrupt；
- 清除/重编定时器相关状态；
- 将 pending 位转发给 S 态；
- 返回后由 S 态 trap handler 处理。

这一步是 `ch1-T2L2` 能看到 `tick` 的关键。

---

## 6. 外部依赖与配置

### 6.1 关键依赖

- `tg-rcore-tutorial-sbi`：提供 `set_timer`、`shutdown`，以及 `nobios` 模式下的 M 态入口与 timer 转发；
- `riscv`：提供 `stvec`、`sie`、`sstatus`、`scause`、`time` 等 CSR 访问。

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

- 通用中断分发框架；
- 中断驱动 UART 输入；
- 缓冲区与异步输出；
- 多设备选择与设备枚举；
- 高级日志系统与格式化打印宏。

---

## 8. 可扩展方向

后续若继续演进，可按以下顺序扩展：

1. 为 UART 增加读取接口与中断处理；
2. 将 `Console` 扩展为更通用的字符设备抽象；
3. 抽出统一的 trap 框架，复用保存/恢复模板；
4. 将 `tick/done` 的定时输出改成更完整的节拍日志；
5. 在 `ch1` 的基础上复用该组件到后续章节。
