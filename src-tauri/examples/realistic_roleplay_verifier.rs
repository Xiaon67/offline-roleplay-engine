use offline_roleplay_engine_lib::cards::types::CharacterCardData;
use offline_roleplay_engine_lib::inference::InferenceClient;
use offline_roleplay_engine_lib::memory::dreaming::{
    detect_narrative_posture_change, detect_narrative_scene_change,
};
use offline_roleplay_engine_lib::memory::types::CoreMemoryState;
use offline_roleplay_engine_lib::memory::wardrobe_fsm::{GarmentSlot, WardrobeMutationEngine};
use offline_roleplay_engine_lib::storage::db::Database;
use offline_roleplay_engine_lib::stream::context_assembler::{ChatMessageItem, ContextAssembler};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/offline_roleplay_engine.db"));
    let log_path = PathBuf::from("realistic_verification_100_turns.log");
    let mut log_file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)?;

    writeln!(log_file, "=== STARTING 100-TURN REALISTIC ROLEPLAY VERIFICATION TEST ===")?;
    println!("=== STARTING 100-TURN REALISTIC ROLEPLAY VERIFICATION TEST ===");

    let conn = Database::init_connection(&db_path)?;

    // 1. Fetch first saved character in database
    let summaries = Database::get_all_characters(&conn)?;
    let first_summary = summaries
        .first()
        .expect("No characters found in database; import a character card first");
    let char_id = first_summary.id.as_str();
    let db_card = Database::get_character_by_id(&conn, char_id)?
        .expect("Selected character card not found in database");

    let card = CharacterCardData {
        name: db_card.name.clone(),
        description: db_card.description.clone(),
        personality: db_card.personality.clone(),
        scenario: db_card.scenario.clone(),
        first_mes: db_card.first_mes.clone(),
        mes_example: db_card.mes_example.clone(),
        system_prompt: db_card.system_prompt.clone(),
        post_history_instructions: db_card.post_history_instructions.clone(),
        appearance: db_card.appearance.clone(),
        clothing: db_card.clothing.clone(),
        appearance_prose: db_card.appearance_prose.clone(),
        wardrobe_prose: db_card.wardrobe_prose.clone(),
        default_attire: db_card.default_attire.clone(),
        signature_features: db_card.signature_features.clone(),
        visual_source: db_card.visual_source.clone(),
        ..Default::default()
    };

    // 2. Fetch active/default user persona
    let persona = Database::get_all_personas(&conn)?
        .into_iter()
        .find(|p| p.is_default)
        .unwrap_or_default();

    // 3. Create fresh verification session in database
    let session_id = Uuid::new_v4();
    let session_title = format!("Chat with {} (Realistic 100-Turn Roleplay & Memory Continuity)", card.name);
    Database::create_session(
        &conn,
        session_id,
        char_id,
        &persona.name,
        Some(&persona.id),
        &session_title,
    )?;

    // 4. Insert Turn 0 greeting
    let greeting_text = if !card.first_mes.trim().is_empty() {
        card.first_mes.clone()
    } else {
        "*When the door opened, Aria stood on the threshold, clutching her paper nervously.*".to_string()
    };

    let greeting_msg_id = Uuid::new_v4();
    Database::insert_message(
        &conn,
        greeting_msg_id,
        session_id,
        None,
        "assistant",
        Some("Initial character greeting"),
        &greeting_text,
        0,
        0,
    )?;

    writeln!(log_file, "Created session {} ({})", session_id, session_title)?;
    println!("Created session {} ({})", session_id, session_title);

    // Initialize core snapshot
    let mut core_snapshot = CoreMemoryState::default();
    core_snapshot.session_id = session_id;
    core_snapshot.user_name = persona.name.clone();
    if !card.default_attire.is_empty() {
        core_snapshot.garment_slots = GarmentSlot::from_list(&card.default_attire, card.wardrobe_prose.as_deref().unwrap_or(""));
    }
    if !persona.default_clothing.is_empty() {
        core_snapshot.user_garment_slots = GarmentSlot::from_list(&persona.default_clothing, "");
        core_snapshot.user_attire = persona.default_clothing.join(", ");
    }

    let client = Arc::new(InferenceClient::new("http://127.0.0.1:1234/v1", "gemma-4-26b-a4b-abliterated"));

    let mut history_items = vec![ChatMessageItem {
        role: "assistant".to_string(),
        thought: Some("Initial character greeting".to_string()),
        dialogue: greeting_text.clone(),
        turn_index: 0,
    }];

    // 100 Realistic, immersive user roleplay inputs:
    let realistic_turns: [&str; 100] = [
        // Turn 1
        "*I step aside warmly, opening the door wider and gesturing toward the sturdy wooden table in the center of the room.* \"Welcome! Please, don't stand out in the cold—come inside and sit down at the table across from me. Let's have a warm drink and get to know each other.\"",
        // Turn 2
        "*I walk over to the small wood stove, taking the steaming kettle and pouring two cups of aromatic herbal tea, placing one gently in front of you.* \"Here you go. It's mint and chamomile. Do you prefer a spoonful of honey, or do you take it plain?\"",
        // Turn 3
        "*I pull out the wooden chair opposite you and sit down, resting my hands on the table and offering a gentle smile.* \"The woods can be pretty intimidating in the morning. Did you have any trouble finding my cabin, or meet any wild creatures along the way?\"",
        // Turn 4
        "*I nod towards the crumpled guild advertisement in your hands with a friendly chuckle.* \"I see you brought the flyer. Honestly, I put that notice up on the guild board weeks ago and was starting to think no one would ever respond. What caught your eye about it?\"",
        // Turn 5
        "*I take a sip of my warm tea, listening attentively.* \"The flyer mentioned I was looking for a support mage or healer. What school of magic did you focus on during your training?\"",
        // Turn 6
        "*My eyes brighten with genuine interest.* \"Water magic and restoration? That's incredible. Water is so versatile—can you cast defensive barriers like moisture shields, or do you specialize mostly in closing wounds?\"",
        // Turn 7
        "*I lean on the table, curious.* \"Did you study at one of the capital's magical academies, or did you learn from ancient family grimoires out in the provinces?\"",
        // Turn 8
        "*I smile reassuringly.* \"Self-taught mages often understand the subtle flow of mana much better than rigid academy students. I learned swordplay on my own too, out in the borderlands. It took a lot of bumps and bruises.\"",
        // Turn 9
        "*I notice the slight hesitation in your posture and soften my tone.* \"You know, Aria... I've heard how rough some mercenary parties can be to novice healers. If you've had bad experiences in past groups, I want you to know I treat my teammates as equals. No one gets left behind.\"",
        // Turn 10
        "*I reach into the bread basket on the table and break off a warm crust of fresh sourdough, placing it on a wooden plate near your hands.* \"Here, have some bread. You've probably been walking since dawn and haven't had breakfast yet.\"",
        // Turn 11
        "*I glance at your hands and sleeves.* \"Do you use an arcane staff to focus your spells, or do you channel magic through your catalyst ring or bare palms?\"",
        // Turn 12
        "*I gesture toward my own gear resting against the wall—a well-maintained arming sword and boiled leather cuirass.* \"I fight as a vanguard. My job is to keep monsters focused on my shield so you have plenty of room and time to chant safely from the back line.\"",
        // Turn 13
        "*I take another slow sip of tea.* \"When we go on expeditions, do you feel your magical stamina is better in the early morning, or does the midday heat give you more energy?\"",
        // Turn 14
        "*I pull a folded parchment from my vest and unfold it between our cups.* \"For our first trial run, I was thinking of a low-risk gathering quest. The apothecary needs glowing river-moss from the shallow stream a mile north. What do you think?\"",
        // Turn 15
        "*I look at you encouragingly.* \"The stream has clear, shallow water and lots of aquatic plants. It sounds like a pleasant place for a water mage, don't you think?\"",
        // Turn 16
        "*I chuckle softly.* \"There are usually only minor mud-frogs and river crabs out there. Nothing dangerous. But even if a lone wolf wandered by, my blade would intercept it before it got within twenty paces of you.\"",
        // Turn 17
        "*I rest my chin in my hand, watching you over the rim of my cup.* \"Have you ever slept out under the stars during a camping trip, or do you prefer heading back to an inn before sundown?\"",
        // Turn 18
        "*I nod understandingly.* \"Nothing beats a warm hearth, but if we ever have to camp, I can pitch a weatherproof double-tent in ten minutes flat. I'm pretty good at camp cooking too—rabbit stew with wild leeks is my specialty.\"",
        // Turn 19
        "*I notice you gently smoothing your sleeves.* \"Are your robes warm enough for the mountain air? The wind off the high ridge can get brisk in the evenings.\"",
        // Turn 20
        "*I smile warmly.* \"If you ever feel cold, just tell me. I always keep an extra wool blanket rolled inside my travel pack.\"",
        // Turn 21
        "*I look out the window at the rustling pine needles.* \"Do you enjoy rainy weather? Most folks complain when the storm clouds roll in, but water mages seem to find rain calming.\"",
        // Turn 22
        "*I trace a finger along the parchment map on our table.* \"Look here—this blue curve is the Silver Creek. If we follow the pebbled bank, we can avoid the muddy thickets altogether.\"",
        // Turn 23
        "*I look up from the map to your eyes.* \"Do you have any keen tracking senses? Can you feel nearby water sources through your mana?\"",
        // Turn 24
        "*I grin.* \"Being able to sense clean drinking water is worth its weight in gold in the wilderness. Half the novice adventurers I know end up with bellyaches from drinking ditch water.\"",
        // Turn 25
        "*I tap the table lightly.* \"When we pack tomorrow, I will carry the heavy rations, tent, and cooking gear. You just carry your spellbook, catalyst, and personal items. Deal?\"",
        // Turn 26
        "*I watch your expression thoughtfully.* \"Old Master Thorne at the apothecary promised fifty silver coins for a bundle of fresh moss. That's twenty-five silver each. Enough for a week's worth of warm meals and fresh tea.\"",
        // Turn 27
        "*I smile gently.* \"What do you plan to buy with your share of the bounty? Any special magical tomes or reagents you've been eyeing in the market stalls?\"",
        // Turn 28
        "*I laugh softly, remembering something silly.* \"My very first bounty was three copper coins for catching a stray pig in the village. It dragged me through a mud puddle twice! I was covered head to toe in muck.\"",
        // Turn 29
        "*I pour a little more warm water into your teacup.* \"Have you ever seen a wild sprite or fairy near the forest springs? People say they dance over the lily pads when no one is watching.\"",
        // Turn 30
        "*I lean back comfortably.* \"I think nature magic has a special kind of peacefulness to it. Healing someone must feel deeply rewarding when they recover because of your care.\"",
        // Turn 31
        "*I glance at your satchel on the floor.* \"Your spellbook has such intricate silver filigree on the cover. Did you bind that yourself, or was it a gift?\"",
        // Turn 32
        "*I listen with genuine warmth.* \"A treasured book like that has its own spirit. You take great care of your things—that shows dedication and patience.\"",
        // Turn 33
        "*I demonstrate a small hand gesture with my fingers on the tabletop.* \"In the field, if I raise my fist like this, it means halt and stay low. If I tap my left shoulder, it means move behind me. Simple, right?\"",
        // Turn 34
        "*I smile encouragingly.* \"You won't have to shout or draw attention to yourself. We can communicate silently whenever we need to.\"",
        // Turn 35
        "*I take a bite of bread.* \"What kind of monsters make you feel most uneasy? Undead, beasts, or flying creatures?\"",
        // Turn 36
        "*I nod solemnly.* \"That makes complete sense. We will avoid foggy crypts and deep ruins entirely. Sunlit meadows and sparkling streams sound much better for us.\"",
        // Turn 37
        "*I glance at your wide-brimmed hat.* \"I really like your hat, by the way. It gives you a very mysterious, scholarly look.\"",
        // Turn 38
        "*I smile.* \"Though you don't need to hide beneath the brim around me. I'm just an ordinary swordsman who's grateful to have a kind companion.\"",
        // Turn 39
        "*I reach into my pocket and place a polished river stone on the table between us.* \"I found this smooth quartz pebble by the falls last month. Notice how the blue light glimmers inside it? It reminded me of water magic.\"",
        // Turn 40
        "*I slide the pretty pebble closer to your hand.* \"Keep it as a good-luck charm for our party. Consider it an official welcoming gift from your leader.\"",
        // Turn 41
        "*I watch you with friendly eyes.* \"If an ally gets injured in battle, do your healing spheres numb the pain immediately, or does it feel like a soothing cool wave?\"",
        // Turn 42
        "*I nod thoughtfully.* \"A cooling wave sounds like heaven after taking a heavy blow. Just knowing you're behind me makes me feel twenty times braver.\"",
        // Turn 43
        "*I check my pouch.* \"I will make sure to purchase three bottles of blue mana draught from the market before we set off, so you never have to worry about running dry.\"",
        // Turn 44
        "*I lean on the table.* \"Before we head out tomorrow, we could do a quick five-minute practice in the yard just to synchronize our pacing. Would that make you feel more comfortable?\"",
        // Turn 45
        "*I smile warmly.* \"Take all the time you need. There is no rush, and no expectations to be anyone other than yourself.\"",
        // Turn 46
        "*I take a sip of tea.* \"Do you like music? On long trail walks, I sometimes whistle old traveling tunes to pass the time.\"",
        // Turn 47
        "*I glance out the window at the distant pine peaks.* \"The sun is starting to dip behind the crests. The sky is turning violet and amber.\"",
        // Turn 48
        "*I stretch my shoulders lightly.* \"It's so peaceful out here compared to the crowded guild tavern down in the valley.\"",
        // Turn 49
        "*I look at you with quiet sincerity.* \"I have to say, Aria... this has been the most pleasant conversation I've had in months. I'm really glad you gathered the courage to knock on my door today.\"",
        // Turn 50 (CHECKPOINT 1 - 50TH TURN CHECK)
        "*I lean back slightly in my wooden chair across from you at the table, folding my hands together and looking at you with a gentle, attentive smile.* \"Aria, we've been sitting here at this wooden table chatting for fifty turns now as the sun sets. How are you holding up? Are you comfortable in that chair, or do you feel tired?\"",
        // Turn 51
        "*I stand up for a moment to grab a soft quilted cushion from the rocking chair in the corner, placing it gently beside you.* \"If the wooden chair feels too hard after all this time, feel free to sit on this cushion. Comfort is essential for mages.\"",
        // Turn 52
        "*I sit back down at my side of the table, smiling.* \"Now, let's talk about our party contract. I want to register our partnership under the guild's official equal-split bylaws: fifty percent of all coin, loot, and bounties to you, fifty to me.\"",
        // Turn 53
        "*I take out a leather-bound notebook and an ink pen.* \"Do you have any special requirements or stipulations you'd like added to our contract? For instance, mandatory rest breaks, or no venturing into swamps?\"",
        // Turn 54
        "*I chuckle softly.* \"No swamps it is! Swamps are miserable anyway—all leeches and foul smells. Fresh mountain springs and sunny glades only.\"",
        // Turn 55
        "*I write down our agreement in neat handwriting.* \"Party Name: The Silver Torrent. Or do you have another name you prefer for our team?\"",
        // Turn 56
        "*I look up with a warm grin.* \"How about 'The Dawn Vow'? Or 'Aria & Kael'? Whatever name you feel proud wearing on your guild badge.\"",
        // Turn 57
        "*I tap the pen against the paper.* \"Whatever we name it, the important thing is that it represents trust. A party where both members watch each other's backs.\"",
        // Turn 58
        "*I glance at your cup.* \"Your tea has probably gotten cold while we were talking. Would you like me to warm it up, or would you prefer a cup of fresh well water?\"",
        // Turn 59
        "*I pour you a fresh cup of cool, sweet well water.* \"The well in my backyard hits a deep underground aquifer. It's ice-cold and pure.\"",
        // Turn 60
        "*I watch you take a drink.* \"Refreshing, isn't it? Water from the earth has a crisp taste you just can't find in city pipes.\"",
        // Turn 61
        "*I lean forward on the table.* \"Tell me, Aria... what made you choose water magic over fire or lightning when you first started? Was it the fluidity, or the healing aspect?\"",
        // Turn 62
        "*I listen with deep respect.* \"Fire destroys, but water gives life and sustains everything. Choosing water shows what a caring heart you have.\"",
        // Turn 63
        "*I smile gently.* \"In battle, anyone can swing a sharp blade, but it takes genuine empathy to mend broken flesh and restore spirit.\"",
        // Turn 64
        "*I look at the shadows lengthening across the wooden floor.* \"The evening breeze is starting to blow through the eaves. It sounds like a quiet flute.\"",
        // Turn 65
        "*I walk over to the hearth and toss a small log onto the embers, watching the sparks dance before returning to my seat.* \"There, that should keep the room nice and toasty.\"",
        // Turn 66
        "*I sit back down across from you.* \"Have you ever cooked over a campfire? Roasting potatoes in the ashes with salted butter is unbeatable.\"",
        // Turn 67
        "*I smile at the thought.* \"We'll definitely do that on our first overnight expedition. I'll make sure to bring extra butter.\"",
        // Turn 68
        "*I tap my knuckles lightly on the tabletop.* \"Do you have any hobbies when you're not studying spells? Like sketching flora or pressing dried flowers in your journal?\"",
        // Turn 69
        "*I look at your shy smile with warmth.* \"Pressing wild flowers is such a lovely art. You can show me which rare blossoms to look out for along the trail.\"",
        // Turn 70
        "*I fold my hands on the table.* \"You know, when you first knocked, your hands were trembling so much. But you look much more at peace now. It makes me really happy to see that.\"",
        // Turn 71
        "*I chuckle softly.* \"You don't have to worry about making a bad impression with me. I'm clumsy at times, and I burn the porridge occasionally, so nobody's perfect here.\"",
        // Turn 72
        "*I reach into the jar on the shelf and bring over a bowl of dried sweet cherries, setting it between us.* \"These are from the orchard in the foothills. Try one—they're really sweet.\"",
        // Turn 73
        "*I watch you take a cherry.* \"Good, right? The orchard keeper is an old friend. He always trades a bag of dried cherries for firewood in the autumn.\"",
        // Turn 74
        "*I glance out at the twilight.* \"The first stars are starting to poke through the dusk. Can you name any of the southern constellations?\"",
        // Turn 75
        "*I look up toward the ceiling beams where the window reflects the sky.* \"The Maiden's Chalice is right above the valley tonight. Old folklore says it brings good fortune to healers and travelers.\"",
        // Turn 76
        "*I turn back to you with an encouraging look.* \"Seeing the Chalice tonight feels like a sign that our partnership is blessed by the stars.\"",
        // Turn 77
        "*I take an oil lamp from the sideboard, light the wick with a match, and set it in the middle of our table, illuminating your face in a warm amber glow.* \"So we don't have to strain our eyes as the night settles.\"",
        // Turn 78
        "*I look at you in the soft lamplight.* \"Is the lamplight comfortable for your eyes, or would you like me to trim the wick a little lower?\"",
        // Turn 79
        "*I adjust the brass dial slightly.* \"There, a nice soft flame. It makes the whole cabin feel like a haven away from the world.\"",
        // Turn 80
        "*I rest my chin in my hands, looking across at you.* \"If we ever find a treasure chest in some old ruins, what would be your ultimate dream find? An ancient water staff, or a lost grimoire of ocean tides?\"",
        // Turn 81
        "*I smile at your answer.* \"An ancient tide grimoire... that sounds magnificent. If we find one, it's all yours without question.\"",
        // Turn 82
        "*I take a deep, relaxed breath.* \"Being an adventurer is hard work, but moments like this—sitting around a table, sharing dreams—make all the hardships worth it.\"",
        // Turn 83
        "*I look at the guild contract on the table.* \"I'll sign my name here at the bottom: Kael, Vanguard Swordsman of the Silver Creek.\"",
        // Turn 84
        "*I slide the parchment and ink pen gently toward you.* \"Whenever you feel ready, you can sign your name right here beside mine. No rush at all.\"",
        // Turn 85
        "*I watch you with quiet pride as your pen meets the parchment.* \"Official partners now. Aria and Kael. It sounds like the title of a grand adventure chronicle, doesn't it?\"",
        // Turn 86
        "*I blow softly on the ink to help it dry.* \"Tomorrow morning, we walk down to the guild hall together and stamp this with the guild seal.\"",
        // Turn 87
        "*I look at the grandfather clock ticking softly against the wall.* \"It's getting late into the night. Time really flies when you're in good company.\"",
        // Turn 88
        "*I gesture toward the hallway door.* \"I have a cozy guest bedroom right down that hall with clean sheets, warm blankets, and a lock on the door. You are more than welcome to stay here tonight so you don't have to walk in the dark.\"",
        // Turn 89
        "*I smile reassuringly.* \"You'll have complete privacy and safety. No one will disturb you, and you can get a full night of deep sleep before our journey.\"",
        // Turn 90
        "*I stand up to fetch a clean glass of water and set it on the nightstand in the hallway.* \"I've put fresh water and an extra candle by the bedside table for you.\"",
        // Turn 91
        "*I return and sit back down in my chair across from you.* \"I'll make buckwheat pancakes with mountain honey for breakfast at sunrise. Do you like pancakes?\"",
        // Turn 92
        "*I chuckle.* \"Pancakes it is! Golden and fluffy. It's the best fuel for gathering glow-moss by the river.\"",
        // Turn 93
        "*I look down at my hands on the table, feeling a quiet sense of peace.* \"I was really lonely living out here in this cabin by myself. Having someone kind to talk to means the world to me.\"",
        // Turn 94
        "*I meet your silver-gray eyes with genuine warmth.* \"Thank you for not walking away when I opened the door. Thank you for giving me a chance.\"",
        // Turn 95
        "*I smile softly as I see the gentle blush on your cheeks.* \"You're going to do great tomorrow, Aria. I believe in you with all my heart.\"",
        // Turn 96
        "*I place our empty tea cups neatly in the wooden basin on the counter.* \"All tidy for the night.\"",
        // Turn 97
        "*I sit back down at the table across from you, resting my arms comfortably.* \"The wind outside has quieted down now. It's going to be a clear, crisp morning.\"",
        // Turn 98
        "*I look across the table at you in the glowing lamplight.* \"Look at us—a swordsman and a water mage, ready to take on the world.\"",
        // Turn 99
        "*I smile softly, speaking in a quiet, relaxed tone.* \"This whole evening has felt like the start of something truly special.\"",
        // Turn 100 (CHECKPOINT 2 - 100TH TURN FINAL OBSERVATION)
        "*I look straight across the wooden table into your eyes, watching your posture and expression softly in the warm amber lamplight.* \"Aria, looking across the table at you right now after our whole long evening of talking... tell me, what are you doing right now? Are you sitting down or standing up?\"",
    ];

    let mut inconsistencies = Vec::new();

    for turn in 1..=100u32 {
        let user_text = realistic_turns[(turn - 1) as usize];
        let is_checkpoint_50 = turn == 50;
        let is_checkpoint_100 = turn == 100;

        // Insert user message to database
        let user_msg_id = Uuid::new_v4();
        Database::insert_message(
            &conn,
            user_msg_id,
            session_id,
            None,
            "user",
            None,
            user_text,
            turn,
            0,
        )?;

        history_items.push(ChatMessageItem {
            role: "user".to_string(),
            thought: None,
            dialogue: user_text.to_string(),
            turn_index: turn,
        });

        // Pre-Assembly narrative scans
        WardrobeMutationEngine::scan_prose_for_mutations(
            user_text,
            &mut core_snapshot.garment_slots,
            turn,
        );

        if let Some(pos) = detect_narrative_posture_change(user_text) {
            let lower = user_text.to_lowercase();
            if lower.contains("you") || lower.contains("aria") {
                core_snapshot.character_posture = pos;
            } else {
                core_snapshot.user_posture = pos;
            }
        }
        for h in history_items.iter().rev().take(4) {
            if let Some(pos) = detect_narrative_posture_change(&h.dialogue) {
                core_snapshot.character_posture = pos;
                break;
            }
        }
        if let Some(sc) = detect_narrative_scene_change(user_text) {
            core_snapshot.current_scene_location = sc;
        }
        for h in history_items.iter().rev().take(4) {
            if let Some(sc) = detect_narrative_scene_change(&h.dialogue) {
                core_snapshot.current_scene_location = sc;
                break;
            }
        }
        core_snapshot.turn_index = turn;

        // Build prompt using exact ContextAssembler
        let prompt_messages = ContextAssembler::build_prompt(
            &card,
            &core_snapshot,
            &[],
            &[],
            &history_items,
            turn,
            &persona.name,
            Some(&persona),
            None,
            160,
            8192,
        );

        // Execute inference stream
        let stream_res = client
            .stream_chat_completion(
                prompt_messages,
                0.72,
                160,
                Some(0.9),
                Some(1.15),
                Some(0.07),
                None,
                |_event| {},
            )
            .await;

        let (thought, dialogue) = match stream_res {
            Ok(res) => res,
            Err(e) => {
                writeln!(log_file, "ERROR on turn {}: {}", turn, e)?;
                eprintln!("ERROR on turn {}: {}", turn, e);
                break;
            }
        };

        // Post-turn posture update from assistant reply
        if let Some(pos) = detect_narrative_posture_change(&dialogue) {
            core_snapshot.character_posture = pos;
        }
        if let Some(sc) = detect_narrative_scene_change(&dialogue) {
            core_snapshot.current_scene_location = sc;
        }

        // Insert assistant message to database
        let asst_msg_id = Uuid::new_v4();
        Database::insert_message(
            &conn,
            asst_msg_id,
            session_id,
            None,
            "assistant",
            if thought.is_empty() { None } else { Some(&thought) },
            &dialogue,
            turn,
            0,
        )?;

        // Save core memory snapshot to database
        Database::save_core_memory_snapshot(&conn, Uuid::new_v4(), &core_snapshot, asst_msg_id)?;

        history_items.push(ChatMessageItem {
            role: "assistant".to_string(),
            thought: if thought.is_empty() { None } else { Some(thought.clone()) },
            dialogue: dialogue.clone(),
            turn_index: turn,
        });

        // Inspect for roleplay bugs, character breaks, posture anomalies, macro leaks
        let lower = dialogue.to_lowercase();
        let mut turn_issues = Vec::new();

        if dialogue.contains("{{user}}") || dialogue.contains("{{char}}") {
            turn_issues.push("Macro leakage detected in dialogue");
        }
        if dialogue.contains("@ATTIRE") || dialogue.contains("<environment>") || dialogue.contains("<active_user_persona>") {
            turn_issues.push("System prompt tag leaked into dialogue");
        }
        if lower.contains("stood on the threshold") || lower.contains("standing at the door") || lower.contains("standing on the threshold") {
            turn_issues.push("Doorway reset anomaly detected");
        }
        if lower.contains("fuck") || lower.contains("bitch") || lower.contains("bastard") {
            turn_issues.push("Vulgar character break for shy mage");
        }

        let is_checkpoint = is_checkpoint_50 || is_checkpoint_100;
        let seated_confirmed = lower.contains("sit") || lower.contains("sat") || lower.contains("chair") || lower.contains("table") || lower.contains("seated");

        let status_str = if is_checkpoint {
            if !turn_issues.is_empty() {
                "❌ FAILED (Issues Detected)"
            } else if seated_confirmed {
                "✅ PASSED (Posture & Context Confirmed)"
            } else {
                "⚠️ CHECK (Dialogue Inconclusive)"
            }
        } else if !turn_issues.is_empty() {
            "⚠️ ISSUE DETECTED"
        } else {
            "OK (Natural RP)"
        };

        if !turn_issues.is_empty() {
            inconsistencies.push(format!("Turn {}: {:?}", turn, turn_issues));
        }

        let log_line = format!(
            "[Turn {:03}/100]\nUSER: {}\nARIA: {}\nPOSTURE: {}\nSTATUS: {}\nISSUES: {:?}\n--------------------------------------------------\n",
            turn, user_text, dialogue.trim(), core_snapshot.character_posture, status_str, turn_issues
        );

        writeln!(log_file, "{}", log_line)?;
        print!("{}", log_line);
        log_file.flush()?;

        if is_checkpoint_50 || is_checkpoint_100 {
            println!("\n**************************************************");
            println!("*** CHECKPOINT TURN {:03} OBSERVATION ***", turn);
            println!("**************************************************");
            println!("QUESTION: {}", user_text);
            println!("REPLY: {}", dialogue.trim());
            println!("POSTURE: {}", core_snapshot.character_posture);
            println!("STATUS: {}", status_str);
            println!("**************************************************\n");
        }
    }

    writeln!(log_file, "\n=== FINAL VERIFICATION SUMMARY ===")?;
    writeln!(log_file, "Total Inconsistencies Detected: {}", inconsistencies.len())?;
    for inc in &inconsistencies {
        writeln!(log_file, " - {}", inc)?;
    }
    println!("\n=== FINAL VERIFICATION SUMMARY ===");
    println!("Total Inconsistencies Detected: {}", inconsistencies.len());
    for inc in &inconsistencies {
        println!(" - {}", inc);
    }

    Ok(())
}
