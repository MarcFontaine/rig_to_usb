use cortex_m::asm;
use stm32f1xx_hal::pac;

pub fn stop() {
    cortex_m::interrupt::free(|_| {
        unsafe {
            let mut cp = cortex_m::Peripherals::steal();
            let dp = pac::Peripherals::steal();

            // 1. PWR-Clock aktivieren
            dp.RCC.apb1enr().modify(|_, w| w.pwren().set_bit());

            cp.SYST.disable_counter();
            cp.SYST.disable_interrupt();

            dp.EXTI.imr().write(|w| w.bits(0));
            dp.EXTI.emr().write(|w| w.bits(0));
            dp.EXTI.pr().write(|w| w.bits(0x0007_FFFF));

            // PDDS = 0 (Stop-Mode statt Standby)
            // LPDS = 0 (Main-Regulator bleibt an -> rauschärmer als Low-Power-Regulator)
            dp.PWR
                .cr()
                .modify(|_, w| w.pdds().clear_bit().lpds().clear_bit());

            cp.SCB.set_sleepdeep();
        }

        asm::dsb();
        loop {
            asm::wfi();
        }
    });
}
