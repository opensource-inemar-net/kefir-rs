// Prevent console window in addition to Slint window in Windows release builds when, e.g., starting the app via file manager. Ignored on other platforms.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;

use jiff::ToSpan;
use pid::Pid;
use rppal::gpio::OutputPin;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::sync::Arc;
use std::sync::Mutex;

slint::include_modules!();

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct ConfigTemperature {
    internal: String,
    fluid: String,
    target: f64,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Config {
    temperature: ConfigTemperature,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub enum Heater {
    WAIT,
    HEAT,
    OFF,
    STOP,
}

impl Heater {
    fn get_text(&self) -> String {
        match self {
            Heater::WAIT => "Wait".to_string(),
            Heater::OFF => "OFF".to_string(),
            Heater::STOP => "Stop".to_string(),
            Heater::HEAT => "HEAT".to_string(),
        }
    }
}

fn read_temperature(
    config: &Config,
    ui: &slint::Weak<AppWindow>,
    target: &Arc<Mutex<f64>>,
    heater: &Arc<Mutex<Heater>>,
    heater_pin: &mut OutputPin,
    pid: &mut Pid<f64>,
    now: jiff::ZonedDateTime,
) -> anyhow::Result<String> {
    let temp_internal_string = std::fs::read_to_string(&config.temperature.internal)?
        .trim()
        .to_string();
    let temp_internal = (temp_internal_string.parse::<i32>()? as f64) / 1000.0;

    let temp_fluid_string = std::fs::read_to_string(&config.temperature.fluid)?
        .trim()
        .to_string();
    let temp_fluid = (temp_fluid_string.parse::<i32>()? as f64) / 1000.0;

    println!("Temperetarure: Internal: {temp_internal} Fluid: {temp_fluid}");

    let target_temp = { target.lock().unwrap().clone() };
    pid.setpoint(target_temp);
    let output = pid.next_control_output(temp_fluid);
    println!("Temperetarure: Internal: {temp_internal} Fluid: {temp_fluid} Control: {output:?}");
    let mut heater = heater.lock().unwrap();
    let result = match *heater {
        Heater::STOP => Heater::STOP,
        Heater::OFF | Heater::WAIT | Heater::HEAT => {
            /*if temp_fluid >= target_temp {
                Heater::OFF
            } else {
                Heater::HEAT
            }*/
            if output.output > 0.0 {
                Heater::HEAT
            } else {
                Heater::OFF
            }
        }
    };
    *heater = result.clone();

    let text = (*heater).get_text();
    let htext = text.clone();
    ui.upgrade_in_event_loop(move |ui| {
        ui.set_fluid(format!("{temp_fluid:.1}").into());
        ui.set_internal(format!("{temp_internal:.1}").into());
        ui.set_heater(text.into());
    })?;
    let h = if let Heater::HEAT = result {
        heater_pin.set_high();
        1
    } else {
        heater_pin.set_low();
        0
    };
    Ok(format!(
        "{now},{temp_internal:.1},{temp_fluid:.1},{h},{}",
        htext
    ))
}

fn main() -> Result<(), Box<dyn Error>> {
    let _ = std::fs::create_dir("./measure");
    let config_contents = std::fs::read_to_string("kefir.toml")?;
    let config: Config = toml::from_str(&config_contents)?;

    let target = std::sync::Arc::new(std::sync::Mutex::new(config.temperature.target));
    let heater = std::sync::Arc::new(std::sync::Mutex::new(Heater::WAIT));

    let ui = AppWindow::new()?;
    ui.set_target(format!("{:.1}", config.temperature.target).into());
    ui.set_heater(Heater::WAIT.get_text().into());

    let ui_temp = ui.as_weak();
    let my_target = target.clone();
    let my_heater = heater.clone();

    std::thread::spawn(move || {
        let gpio = rppal::gpio::Gpio::new().unwrap();
        let mut heater_pin = gpio.get(14).unwrap().into_output_low();
        let mut pid: Pid<f64> = Pid::new(my_target.lock().unwrap().clone(), 1.0_f64);
        pid.p(10.0, 100.0);
        let now = jiff::ZonedDateTime::now()
            .round(jiff::Unit::Second)
            .unwrap();
        let mut testnow = now.checked_sub(1_i32.days()).unwrap();
        //let mut filename=format!("./measure/Data{}.csv",)
        let mut filename = ",/measure/dummy.csv".to_string();

        loop {
            let now = jiff::ZonedDateTime::now()
                .round(jiff::Unit::Second)
                .unwrap();
            let day = now.round(jiff::Unit::Day).unwrap();
            if day != testnow {
                filename = format!("./measure/Data{}.csv", now.strftime("%Y%m%d_%H%M%S"));
                let mut file = std::fs::File::options()
                    .append(true)
                    .create(true)
                    .open(&filename)
                    .unwrap();
                writeln!(&mut file, "Time,Internal,Fluid,Heat,Heater").unwrap();
                testnow = day;
            }
            let res = read_temperature(
                &config,
                &ui_temp,
                &my_target,
                &my_heater,
                &mut heater_pin,
                &mut pid,
                now,
            );
            match res {
                Err(e) => println!("Error in Reading Temperature {e:?}"),
                Ok(x) => {
                    let mut file = std::fs::File::options()
                        .append(true)
                        .open(&filename)
                        .unwrap();
                    writeln!(&mut file, "{x}").unwrap();
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });

    //let ui_handle = ui.as_weak();
    ui.on_request_exit(move || {
        let _ = slint::quit_event_loop();
    });

    {
        let uix = ui.as_weak();
        let target = target.clone();
        ui.on_request_hot(move || {
            if let Ok(mut x) = target.try_lock() {
                *x += 1.0;
                uix.unwrap().set_target(format!("{:.1}", *x).into());
            }
        });
    };
    {
        let uix = ui.as_weak();
        let target = target.clone();
        ui.on_request_cool(move || {
            if let Ok(mut x) = target.try_lock() {
                *x -= 1.0;
                uix.unwrap().set_target(format!("{:.1}", *x).into());
            }
        });
    };
    {
        let uix = ui.as_weak();
        let heater = heater.clone();
        ui.on_request_heater(move || {
            if let Ok(mut x) = heater.try_lock() {
                let n = match *x {
                    Heater::WAIT => Heater::STOP,
                    Heater::OFF => Heater::STOP,
                    Heater::STOP => Heater::WAIT,
                    Heater::HEAT => Heater::STOP,
                };
                *x = n;
                let text: String = (*x).get_text();
                uix.unwrap().set_heater(text.into());
            }
        });
    }

    ui.run()?;

    Ok(())
}
