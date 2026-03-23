# ch1-T2L1 增量设计实现文档

> 记录从“使用 SBI 输出字符”到“使用 S-Mode UART MMIO 输出字符”的实现迁移过程。

## 1. 目标与约束

本次增量任务是将 `ch1-T2L1` 从“通过 SBI 输出字符”的最小样例，改造成“通过 S-Mode 实现 NS16550a 串口驱动输出字符”的极简内核 crate。

目标：

1. 保持 `ch1` 的裸机入口与关机流程不变；
2. 把字符输出从 `console_putchar` 迁移到 UART0 MMIO；
3. 尽量把代码集中在 `ch1-T2L1` 目录下；
4. 新增一个可复用的功能组件 crate：`tg-rcore-tutorial-T2L1`。

约束：

- 保持 `#![no_std]`、`#![no_main]`；
- 不引入复杂的设备框架或中断框架；
- 继续使用 `tg-sbi` 的 `shutdown` 作为最终退出路径。

---

## 2. 设计规划

按最小可行路径拆分为 4 步：

1. 设计组件接口：抽象出 `Console` trait 与 UART 设备对象；
2. 落地 UART 组件：实现 `Ns16550aUart`，支持 `init()`、`put_char()`、`put_str()`；
3. 改造内核入口：在 `rust_main` 中使用 UART 输出字符串；
4. 运行验证：执行 `cargo check` 与 `cargo run`，确认输出与关机均正常。

---

## 3. 组件 crate 设计

### 3.1 文件组织

新增 `tg-rcore-tutorial-T2L1`：

- `Cargo.toml`：最小 crate 元数据；
- `src/lib.rs`：UART 驱动与输出抽象。

### 3.2 接口设计

组件库只暴露三个核心部分：

- `VIRT_UART0`：QEMU virt 平台 UART0 基地址；
- `Console`：字符输出 trait；
- `Ns16550aUart`：UART 设备对象。

`Console` 的默认 `put_str()` 实现逐字节调用 `put_char()`，让上层逻辑只需要处理字符串。

### 3.3 UART 寄存器访问

`Ns16550aUart` 采用最直接的 MMIO 方式：

- `MCR`：设置 DTR/RTS/AUX_OUTPUT2；
- `IER`：打开接收中断位（保留最小初始化语义）；
- `LSR`：轮询 `THR_EMPTY`；
- `THR`：写入待发送字符。

这一实现与教学示例中的 NS16550a 寄存器模型保持一致，便于理解串口输出的真实硬件流程。

---

## 4. 内核入口改造

### 4.1 旧路径

原始版本中：

- `rust_main()` 中逐字节调用 `tg_sbi::console_putchar()`；
- 输出路径完全依赖 SBI 代理。

### 4.2 新路径

改造后：

1. `rust_main()` 创建 `Ns16550aUart::new(VIRT_UART0)`；
2. 调用 `uart.init()`；
3. 通过 `uart.put_str("Hello, world!\n")` 输出；
4. 调用 `shutdown(false)` 退出。

这样保留了 `shutdown` 的最小关机闭环，同时将字符输出替换为真正的 S-Mode 串口驱动。

---

## 5. 验证过程

### 5.1 编译验证

执行 `cargo check` 后通过，说明：

- 新增组件 crate 可被 workspace 正确解析；
- `main.rs` 对新 trait / 新设备对象的调用无类型错误；
- `tg-sbi` 的依赖路径与 `nobios` 特性仍然可用。

### 5.2 运行验证

执行 `cargo run` 后：

- QEMU 正常启动；
- 串口输出出现 `Hello, world!`；
- 程序正常关机退出。

这说明“入口设栈 → UART 输出 → SBI 关机”完整闭环已建立。

---

## 6. 调试与修正

### 问题 1：依赖路径解析错误

现象：

- `cargo run` 报错尝试在 `ch1-T2L1` 内部查找 `tg-rcore-tutorial-sbi`。

原因：

- 依赖路径写成了相对当前 crate 的错误位置。

修复：

- 将 `tg-sbi` 依赖路径修正为 `../tg-rcore-tutorial-sbi`。

### 问题 2：共享组件与内核入口的职责边界

现象：

- 需要在尽量少改动 `main.rs` 的前提下完成输出路径切换。

修复：

- 将设备寄存器细节全部放入组件 crate；
- `main.rs` 仅保留“初始化 + 打印 + 关机”的编排逻辑。

---

## 7. 最终结果

已完成：

- 新增独立的 T2L1 功能组件 crate；
- `ch1-T2L1` 不再通过 SBI 输出字符，而改为通过 S-Mode UART MMIO 输出；
- 仍保留 `shutdown` 作为最终退出方式；
- `cargo check` 与 `cargo run` 均已验证通过。

---

## 8. 后续建议

1. 为 UART 增加输入与中断支持；
2. 将 `Console` trait 进一步扩展为更通用的字符设备接口；
3. 抽取统一的打印宏，减少上层重复代码；
4. 将该组件在后续章节中复用，形成教学内核的公共设备层。
