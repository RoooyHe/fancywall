//! EPD0426A02 on Raspberry Pi 4, SPI0 CE0. BCM pin numbering.
use super::lut::LUT;
use std::{
    thread::sleep,
    time::{Duration, Instant},
};
use yunnan_flower_frame_poc::AppResult;

const DC: i32 = 25;
const RESET: i32 = 17;
const BUSY: i32 = 24;
const PULL_UP: i32 = 32;

#[link(name = "liblgpio.so.1", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn lgGpiochipOpen(dev: i32) -> i32;
    fn lgGpiochipClose(handle: i32) -> i32;
    fn lgGpioClaimInput(handle: i32, flags: i32, pin: i32) -> i32;
    fn lgGpioClaimOutput(handle: i32, flags: i32, pin: i32, value: i32) -> i32;
    fn lgGpioRead(handle: i32, pin: i32) -> i32;
    fn lgGpioWrite(handle: i32, pin: i32, value: i32) -> i32;
    fn lgSpiOpen(dev: i32, channel: i32, baud: i32, flags: i32) -> i32;
    fn lgSpiClose(handle: i32) -> i32;
    fn lgSpiWrite(handle: i32, data: *const u8, count: i32) -> i32;
}
fn check(op: &str, code: i32) -> AppResult<i32> {
    if code < 0 {
        return Err(format!("{op}: lgpio error {code}").into());
    }
    Ok(code)
}
struct Chip(i32);
impl Drop for Chip {
    fn drop(&mut self) {
        unsafe {
            lgGpiochipClose(self.0);
        }
    }
}
struct Panel {
    chip: Chip,
    spi: i32,
}
impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            lgSpiClose(self.spi);
        }
    }
}
fn delay(ms: u64) {
    sleep(Duration::from_millis(ms));
}

impl Panel {
    fn open() -> AppResult<Self> {
        // Owned handles close on every return path, including partial setup.
        unsafe {
            let chip = Chip(check("gpiochip0", lgGpiochipOpen(0))?);
            for pin in [DC, RESET] {
                check("claim output", lgGpioClaimOutput(chip.0, PULL_UP, pin, 1))?;
            }
            check("claim BUSY", lgGpioClaimInput(chip.0, PULL_UP, BUSY))?;
            let spi = check("SPI0.0", lgSpiOpen(0, 0, 1_000_000, 0))?;
            Ok(Self { chip, spi })
        }
    }
    fn set(&self, pin: i32, value: i32) -> AppResult<()> {
        check("GPIO write", unsafe {
            lgGpioWrite(self.chip.0, pin, value)
        })?;
        Ok(())
    }
    fn high(&self, pin: i32) -> AppResult<bool> {
        Ok(check("GPIO read", unsafe { lgGpioRead(self.chip.0, pin) })? != 0)
    }
    fn write(&self, data: &[u8]) -> AppResult<()> {
        for part in data.chunks(4096) {
            // Blocking write, slice stays alive for the entire transfer.
            let n = check("SPI write", unsafe {
                lgSpiWrite(self.spi, part.as_ptr(), part.len() as i32)
            })?;
            if n as usize != part.len() {
                return Err("short SPI write".into());
            }
        }
        Ok(())
    }
    fn cmd(&self, code: u8, data: &[u8]) -> AppResult<()> {
        self.set(DC, 0)?;
        self.write(&[code])?;
        self.set(DC, 1)?;
        self.write(data)
    }
    fn ready(&self, stage: &str, pulse: bool) -> AppResult<()> {
        let start = Instant::now();
        let mut seen = false;
        loop {
            if self.high(BUSY)? {
                seen = true;
                if start.elapsed() >= Duration::from_secs(15) {
                    return Err(format!("{stage}: BUSY stuck high").into());
                }
            } else if seen || !pulse {
                println!("{stage}: ready after {:.3}s", start.elapsed().as_secs_f32());
                return Ok(());
            } else if start.elapsed() >= Duration::from_secs(1) {
                return Err(format!("{stage}: missing BUSY pulse").into());
            }
            delay(2);
        }
    }
    fn window(&self) -> AppResult<()> {
        self.cmd(0x11, &[1])?;
        self.cmd(0x44, &[0, 0, 0x1f, 3])?;
        self.cmd(0x45, &[0xdf, 1, 0, 0])?;
        self.cmd(0x4e, &[0, 0])?;
        self.cmd(0x4f, &[0xdf, 1])
    }
    fn init(&self) -> AppResult<()> {
        delay(10);
        if !self.high(RESET)? {
            return Err("RST stuck low".into());
        }
        self.set(RESET, 0)?;
        delay(10);
        let stuck = self.high(RESET);
        self.set(RESET, 1)?;
        delay(20);
        if stuck? || !self.high(RESET)? {
            return Err("RST pulse failed".into());
        }
        self.ready("reset", false)?;
        self.cmd(0x12, &[])?;
        delay(10);
        self.ready("soft reset", false)?;
        self.cmd(0x0c, &[0xae, 0xc7, 0xc3, 0xc0, 0x80])?;
        self.cmd(0x01, &[0xdf, 1, 2])?;
        self.cmd(0x3c, &[0])?;
        self.cmd(0x18, &[0x80])?;
        self.window()?;
        self.cmd(0x32, &LUT)?;
        self.cmd(0x03, &LUT[105..106])?;
        self.cmd(0x04, &LUT[106..109])?;
        self.cmd(0x2c, &LUT[109..110])
    }
}

pub fn refresh(buffers: &[Vec<u8>; 2]) -> AppResult<()> {
    let p = Panel::open()?;
    p.init()?;
    for (command, plane) in [0x26, 0x24].into_iter().zip(buffers) {
        p.window()?;
        p.cmd(command, plane)?;
        println!("RAM {command:#x}: {} bytes", plane.len());
    }
    p.cmd(0x22, &[0xc0])?;
    p.cmd(0x20, &[])?;
    p.ready("power on", true)?;
    p.window()?;
    p.cmd(0x21, &[0, 0])?;
    p.cmd(0x22, &[0xc7])?;
    p.cmd(0x20, &[])?;
    p.ready("full refresh", true)?;
    p.cmd(0x10, &[3])?;
    delay(50);
    if !p.high(BUSY)? {
        return Err("sleep: expected BUSY high".into());
    }
    println!("deep sleep: BUSY high");
    Ok(())
}

// Optional normally-open switch, BCM 22 to ground. The panel service
// owns its own SPI and GPIO handles only while a refresh is in progress.
pub fn watch_button() -> AppResult<()> {
    const PIN: i32 = 22;
    let chip = Chip(check("button chip", unsafe { lgGpiochipOpen(0) })?);
    check("button input", unsafe {
        lgGpioClaimInput(chip.0, PULL_UP, PIN)
    })?;
    let mut button = super::button::Button::default();
    loop {
        let pressed = check("button read", unsafe { lgGpioRead(chip.0, PIN) })? == 0;
        if button.sample(pressed)
            && let Err(e) = super::run(true, None, true)
        {
            eprintln!("button: {e}");
        }
        delay(20);
    }
}

pub(super) fn advance() -> AppResult<bool> {
    use yunnan_flower_frame_poc::{
        flower_store::project_database, service::SceneService, settings::FrameSettings,
    };
    let store = project_database()?;
    let settings = FrameSettings::from_store(&store)?;
    let service = SceneService::new(store);
    let Some(next) = settings.next_choice(&service, false)? else {
        println!("button ignored: daily rotation off, locked, or too few flowers");
        return Ok(false);
    };
    service.repository().change_bouquet(settings.choice, next)
}
