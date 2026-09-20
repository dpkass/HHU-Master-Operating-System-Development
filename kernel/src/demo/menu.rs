use crate::demo::{lesson1, lesson2, lesson4, lesson6, lesson7};
use crate::device::terminal::terminal;
use crate::library::input;

pub fn run() {
    loop {
        run_selection();

        println!("");
        println!("");
        println!("Demo over. Press Enter to return to the menu.");

        input::wait_for_return();
        println!("");
        println!("");
        println!("");
    }
}

fn run_selection() {
    terminal().lock().clear();

    println!("Demo Menu:");
    println!("1. Text Demo");
    println!("2. Keyboard Demo");
    println!("3. Heap Demo");
    println!("4. PC Speaker Demo");
    println!("5a. Coroutine Demo");
    println!("5b. Cooperative Multithreading Demo");
    println!("5c. Preemptive Multithreading Demo");
    println!("6. Peanut-GB Demo");
    println!("7a. Sleep Demo");
    println!("7b. Join Demo");
    println!("7c. Priority Demo");
    println!("");
    println!("");

    let selection = input::read_char();
    let sub_selection = match selection {
        '5' | '7' => Some(input::read_char()),
        _ => None,
    };

    terminal().lock().clear();

    match (selection, sub_selection) {
        ('1', _) => lesson1::text_demo(),
        ('2', _) => lesson1::keyboard_demo(),
        ('3', _) => lesson2::heap_demo(),
        ('4', _) => lesson2::speaker_demo(),
        ('5', Some('a')) => lesson4::coroutine_demo(),
        ('5', Some('b')) => lesson4::cooperative_multithreading_demo(),
        ('5', Some('c')) => lesson4::preemptive_multithreading_demo(),
        ('6', _) => lesson6::peanut_gb::play("roms/2048.gb", Some("gameboy.sav")),
        ('7', Some('a')) => lesson7::sleep_demo(),
        ('7', Some('b')) => lesson7::join_demo(),
        ('7', Some('c')) => lesson7::priority_demo(),
        _ => println!("Unknown Action"),
    }
}
