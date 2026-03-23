use core::ptr::{read_volatile, write_volatile};

pub const VIRT_UART0: usize = 0x1000_0000;

const REG_THR: usize = 0x00;
const REG_IER: usize = 0x01;
const REG_MCR: usize = 0x04;
const REG_LSR: usize = 0x05;

const IER_RX_AVAILABLE: u8 = 1 << 0;
const MCR_DATA_TERMINAL_READY: u8 = 1 << 0;
const MCR_REQUEST_TO_SEND: u8 = 1 << 1;
const MCR_AUX_OUTPUT2: u8 = 1 << 3;
const LSR_THR_EMPTY: u8 = 1 << 5;

pub trait Console {
    fn put_char(&mut self, ch: u8);

    fn put_str(&mut self, s: &str) {
        for ch in s.bytes() {
            self.put_char(ch);
        }
    }
}

pub struct Ns16550aUart {
    base_addr: usize,
}

impl Ns16550aUart {
    pub const fn new(base_addr: usize) -> Self {
        Self { base_addr }
    }

    pub fn init(&mut self) {
        let mcr = MCR_DATA_TERMINAL_READY | MCR_REQUEST_TO_SEND | MCR_AUX_OUTPUT2;
        self.write_reg(REG_MCR, mcr);
        self.write_reg(REG_IER, IER_RX_AVAILABLE);
    }

    #[inline]
    fn reg_ptr(&self, offset: usize) -> *mut u8 {
        (self.base_addr + offset) as *mut u8
    }

    #[inline]
    fn read_reg(&self, offset: usize) -> u8 {
        unsafe { read_volatile(self.reg_ptr(offset).cast_const()) }
    }

    #[inline]
    fn write_reg(&self, offset: usize, value: u8) {
        unsafe {
            write_volatile(self.reg_ptr(offset), value);
        }
    }
}

impl Console for Ns16550aUart {
    fn put_char(&mut self, ch: u8) {
        while self.read_reg(REG_LSR) & LSR_THR_EMPTY == 0 {}
        self.write_reg(REG_THR, ch);
    }
}
