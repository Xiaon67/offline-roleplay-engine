use offline_roleplay_engine_lib::stream::context_assembler::ContextAssembler;

fn main() {
    println!(
        "{} linked successfully!",
        std::any::type_name::<ContextAssembler>()
    );
}
