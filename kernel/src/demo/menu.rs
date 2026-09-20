use crate::demo::{lesson1, lesson2, lesson4, lesson6, lesson7};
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

    match input::read_char() {
        '1' => lesson1::text_demo(),
        '2' => lesson1::keyboard_demo(),
        '3' => lesson2::heap_demo(),
        '4' => lesson2::speaker_demo(),
        '5' => match input::read_char() {
            'a' => lesson4::coroutine_demo(),
            'b' => lesson4::cooperative_multithreading_demo(),
            'c' => lesson4::preemptive_multithreading_demo(),
            _ => println!("Unknown Action"),
        },
        '6' => lesson6::peanut_gb::play("roms/2048.gb", Some("gameboy.sav")),
        '7' => match input::read_char() {
            'a' => lesson7::sleep_demo(),
            'b' => lesson7::join_demo(),
            'c' => lesson7::priority_demo(),
            _ => println!("Unknown Action"),
        },
        _ => println!("Unknown Action"),
    }
}
