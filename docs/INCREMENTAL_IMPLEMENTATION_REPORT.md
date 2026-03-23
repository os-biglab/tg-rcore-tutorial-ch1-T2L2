# ch1-T2L2 增量设计实现文档

> 记录从“最小 UART 输出”扩展到“时钟中断定时输出”的实现迁移过程。

## 1. 目标与约束

本次增量任务是将 `ch1-T2L2` 从“通过 S-Mode UART 输出字符串”的最小样例，改造成“通过时钟中断周期性输出字符”的极简内核 crate。

目标：

1. 保持 `ch1` 的裸机入口与关机流程不变；
2. 在 S 态建立 trap 向量，能够接收 timer interrupt；
3. 每次时钟中断到来时输出一行 `tick`；
4. 在输出固定次数后打印 `done` 并正常关机；
5. 尽量保持代码集中在 `ch1-T2L2` 目录下，但必要时修复 `tg-sbi` 的时钟转发链路。

约束：

- 保持 `#![no_std]`、`#![no_main]`；
- 不引入复杂的线程、进程或用户态框架；
- 继续使用 `tg-sbi` 的 `shutdown` 作为最终退出路径。

---

## 2. 设计规划

按最小可行路径拆分为 5 步：

1. 设计 S 态 trap 入口：保存/恢复寄存器，并调用 Rust handler；
2. 编排 timer 初始化：配置 `stvec`、`sie.stimer`、`sstatus.sie`；
3. 使用 `set_timer` 安排第一次定时中断，并在 handler 中持续重编程；
4. 将主循环改成 `wfi` 等待中断；
5. 验证 `cargo run` 能否真正看到 `tick/done`。

---

## 3. S 态 trap 设计

### 3.1 trap 入口

本章新增了 `__s_trap_entry`，它的职责是：

- 保存所有会被 Rust 代码破坏的通用寄存器；
- 调用 `supervisor_trap_handler()`；
- 恢复寄存器；
- 执行 `sret` 返回到 S 态被打断的位置。

这一步是 `ch1-T2L2` 是否能“回到 loop”的关键。

### 3.2 trap handler

`supervisor_trap_handler()` 的职责是：

- 读取 `scause`；
- 判断是否为 `SupervisorTimer` / `UserTimer`；
- 输出 `tick`；
- 使用 `set_timer(time::read64() + TIMER_INTERVAL)` 安排下一次中断；
- 到达预设次数后输出 `done` 并关机。

---

## 4. timer 中断链路设计

### 4.1 S 态侧

`rust_main()` 完成：

- UART 初始化；
- `stvec` 指向 S 态 trap 入口；
- `sie::set_stimer()` 打开 S 态 timer interrupt；
- `sstatus::set_sie()` 打开全局中断；
- 调用 `set_timer(...)` 安排第一次中断；
- 进入 `wfi` 等待中断。

### 4.2 M 态侧

`tg-sbi` 负责定时器底层部分：

- 处理来自 S 态的 `set_timer` ecall；
- 向 `mtimecmp` 写入比较值；
- 在 M 态 trap 中识别 machine timer interrupt；
- 将其转发成 S 态可见的 `STIP`；
- 返回到 S 态，让 S 态进入自己的 trap handler。

这意味着：

- **真正的 timer 来源在 M 态**；
- **真正的业务处理在 S 态**。

---

## 5. 调试与修正过程

### 问题 1：S 态一直看不到 `tick`

现象：

- `cargo run` 只看到启动提示，没有 `tick` / `done`。

原因分析：

- S 态 trap 入口与 `stvec` 已经配置；
- 但 timer 事件没有真正进入 S 态；
- 根因在 `tg-sbi` 的 M 态 timer 转发链路。

### 问题 2：M 态 timer 转发没有真正生效

现象：

- `tg-sbi/src/msbi.rs` 中 `handle_timer()` 曾将开启 `MTIE` 的代码注释掉。

原因分析：

- 只写 `mtimecmp` 不足以让 S 态看到定时器中断；
- M 态还必须接收 machine timer interrupt，并把它转发为 `STIP`。

修复：

- 在 `tg-sbi/src/m_entry.asm` 中补充 machine timer 中断分支；
- 在定时器分支里关闭 `MTIE`，设置 `mip.STIP`，再 `mret` 返回；
- 同时让 `ch1-T2L2` 以本地 `path` 依赖方式引用修复后的 `tg-sbi`。

### 问题 3：运行时输出难以确认

现象：

- 早期只输出过一次启动字符串。

修复：

- 将 timer handler 改成每次输出 `tick` 并在次数到达后输出 `done`；
- 用 `wfi` 代替空转 `spin_loop()`，便于体现“等待中断”的语义。

---

## 6. 验证结果

### 6.1 编译验证

- `cargo run` 能正常编译 `ch1-T2L2`；
- `tg-sbi` 的本地修复版本能被正确链接；
- `stvec`、`sie`、`sstatus`、`scause`、`time` 的使用均通过编译。

### 6.2 运行验证

最终运行结果能够看到：

- 启动提示；
- 连续 6 次 `tick`；
- `done`；
- 正常退出。

这说明“`set_timer` → M 态 timer → `STIP` → S 态 trap → `sret` 回到 `wfi`”的链路已经打通。

---

## 7. 最终结果

已完成：

- S 态 trap 入口与返回路径；
- 定时中断驱动的周期性字符输出；
- M/S 态之间的 timer 转发修复；
- 正常关机闭环。

---

## 8. 后续建议

1. 将 `tick` 改成更丰富的节拍日志；
2. 提取通用 trap 保存/恢复模板；
3. 进一步整理 `tg-sbi` 的 timer 转发注释，降低理解成本；
4. 将这条中断链路作为后续章节的参考实现。
