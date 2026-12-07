// const RED : &str = "\u{001b}[31m";
const WHT : &str = "\u{001b}[0m";
const YLW : &str = "\u{001b}[33m";
const GRN : &str = "\u{001b}[32m";

const WORDS : [&str; 5] = ["rotas", "opera", "tenet", "arepo", "sator"];

const TOP : &str = "┌───┬───┬───┬───┬───┐";  // Top border
const MID : &str = "├───┼───┼───┼───┼───┤";  // Middle border
const BOT : &str = "└───┴───┴───┴───┴───┘";  // Bottom border

fn main() {

    fn print_letter(a:char, c:&str) {
        // prints char 'a' in the color specified by 'c'
       print!("{c}{a}{WHT}"); 
    }

    fn print_row(s:&str) {
        //println!("{}", s);
        print!("│ ");


        // MAKE THIS LOOP OVER a number instead of characters.
        // should fix stuff
        for c in s.chars() {
            print_letter(c, WHT);
            print!(" │ ");
        }
        println!();
    }

    fn print_board(guesses: &[String; 6]) {
        println!("\u{001b}[2J"); // clears the screen
        println!("{TOP}");
        
        for i in 0..5 {
            print_row(&guesses[i]);
            println!("{MID\n}");
        }
        print_row(&guesses[5]);
        println!("{BOT}");
    }
    
    fn wordle() {
        let mut state : bool = true;
        let mut attempts : i32 = 0;
        let mut guesses : [String; 6] = Default::default(); 
        
        println!("\u{001b}[2J"); // clears the screen

        print_board(&guesses);

        while state {
            let mut guess = String::new();
            std::io::stdin().read_line(&mut guess).unwrap(); // gets input from terminal
            print_row(&guess);
            guesses[attempts as usize] = guess;
            print_board(&guesses);
            attempts += 1;
        }

    }

    wordle();


    // random number sourdough starter
    let mut devrnd = std::fs::File::open("/dev/urandom").unwrap();

    let mut buffer = [0u8; (usize::BITS / 8) as usize]; // param1 is initial value, param2 is
                                                        // number of items
    std::io::Read::read_exact(&mut devrnd, &mut buffer).unwrap(); // read_exact reads enough bytes
                                                                  // to exactly fill the buffer
    let secret = usize::from_ne_bytes(buffer); // from_ne_bytes convertes byte array into number
                                               // using my computer's native endianness
    let answer : String = String::from(WORDS[secret % WORDS.len()]);
    println!("secret: {secret}\nanswer: {answer}");
    //print_row(answer);


}
