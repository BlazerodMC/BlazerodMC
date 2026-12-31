# Parity: Inventories

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| INV-0001 | `anvil` menu | reports/registries.json (menu) | #70 | done | #829 | `game::window::anvil_tests::a_right_click_opens_the_anvil_and_shows_its_price` |
| INV-0002 | `beacon` menu | reports/registries.json (menu) | #70 | done | #PRNUM | game::beacons::tests::its_window_takes_one_payment_and_shows_its_values |
| INV-0003 | `blast_furnace` menu | reports/registries.json (menu) | #70 | done | #551, #894 | game::furnaces::menu_tests::each_furnace_opens_its_menu_with_its_values |
| INV-0004 | `brewing_stand` menu | reports/registries.json (menu) | #70 | done | #822 | `game::furnaces::brewing_menu_tests::the_window_opens_and_shows_the_brew_and_the_fuel`, `game::furnaces::brewing_menu_tests::a_brew_is_followed_in_the_window` |
| INV-0005 | `cartography_table` menu | reports/registries.json (menu) | #70 | done | #905 | `game::window::cartography_tests::a_right_click_opens_the_table` |
| INV-0006 | `crafter_3x3` menu | reports/registries.json (menu) | #70 | done | | game::window::crafter_tests::a_right_click_opens_the_window_of_a_crafter |
| INV-0007 | `crafting` menu | reports/registries.json (menu) | #70 | done | #894 | game::window::tests::a_right_click_opens_the_table_and_shows_its_slots |
| INV-0008 | `enchantment` menu | reports/registries.json (menu) | #70 | done | #833 | `game::window::enchanting_tests::a_right_click_opens_the_table_and_tells_its_ten_values` |
| INV-0009 | `furnace` menu | reports/registries.json (menu) | #70 | done | #551, #894 | game::furnaces::menu_tests::each_furnace_opens_its_menu_with_its_values |
| INV-0010 | `generic_3x3` menu | reports/registries.json (menu) | #70 | done | #945 | game::window::container_tests::droppers_and_dispensers_open_as_a_square_and_schedule_no_tick_for_it |
| INV-0011 | `generic_9x1` menu | reports/registries.json (menu) | #70 | todo | | |
| INV-0012 | `generic_9x2` menu | reports/registries.json (menu) | #70 | todo | | |
| INV-0013 | `generic_9x3` menu | reports/registries.json (menu) | #70 | done | #968 | game::window::ender_tests::it_opens_as_three_rows_with_its_lid_and_its_sounds |
| INV-0014 | `generic_9x4` menu | reports/registries.json (menu) | #70 | todo | | |
| INV-0015 | `generic_9x5` menu | reports/registries.json (menu) | #70 | todo | | |
| INV-0016 | `generic_9x6` menu | reports/registries.json (menu) | #70 | done | #894 | game::window::container_tests::a_double_chest_shows_its_right_half_first |
| INV-0017 | `grindstone` menu | reports/registries.json (menu) | #70 | done | #794 | `game::window::grindstone_tests::a_right_click_opens_the_grindstone` |
| INV-0018 | `hopper` menu | reports/registries.json (menu) | #71 | done | #907 | a_hopper_opens_as_a_menu_of_five_slots |
| INV-0019 | `jukebox` menu | reports/registries.json (menu) | #71 | todo | | |
| INV-0020 | `lectern` menu | reports/registries.json (menu) | #71 | done | #1146 | game::lectern::tests::the_book_is_taken_back_and_the_screen_closes |
| INV-0021 | `loom` menu | reports/registries.json (menu) | #71 | done | #771 | `game::window::loom_tests::a_right_click_opens_the_loom_with_no_pattern` |
| INV-0022 | `merchant` menu | reports/registries.json (menu) | #71 | todo | | |
| INV-0023 | `shulker_box` menu | reports/registries.json (menu) | #71 | done | #979 | `it_opens_as_three_rows_and_its_lid_is_seen_and_heard` |
| INV-0024 | `smithing` menu | reports/registries.json (menu) | #71 | done | #760 | `game::window::smithing_tests::a_right_click_opens_the_table_without_an_error` |
| INV-0025 | `smoker` menu | reports/registries.json (menu) | #71 | done | #551, #894 | game::furnaces::menu_tests::each_furnace_opens_its_menu_with_its_values |
| INV-0026 | `stonecutter` menu | reports/registries.json (menu) | #71 | done | #748 | `game::window::stonecutter_tests::a_right_click_opens_the_stonecutter_and_says_nothing_is_chosen` |
| INV-0027 | Container click: menu ID, validity, slot index; spectator or dead = resynchronization | server/network/ServerGamePacketListenerImpl.java handleContainerClick | #71 | done | #404 | `game::visibility::tests::equipment::only_a_click_vanilla_answers_is_answered` |
| INV-0028 | Diverging state ID: full resynchronization, otherwise differential from the client's hashes | server/network/ServerGamePacketListenerImpl.java handleContainerClick | #71 | todo | | |
| INV-0029 | Creative slot: valid slots 1-45 and stack size, dropping limited by anti-spam | server/network/ServerGamePacketListenerImpl.java handleSetCreativeModeSlot | #71 | todo | | |
| INV-0030 | Menu button validated then broadcast | server/network/ServerGamePacketListenerImpl.java handleContainerButtonClick | #71 | todo | | |
| INV-0031 | Recipe placement from the book: recipe unlocked, placement possible, ghost if ingredients are missing | server/network/ServerGamePacketListenerImpl.java handlePlaceRecipe | #71 | done | #1045 | `game::recipes::tests::a_click_on_a_recipe_fills_the_grid_and_the_client_is_told` |
| INV-0032 | Selection of a villager trade and automatic moving of ingredients | server/network/ServerGamePacketListenerImpl.java handleSelectTrade | #71 | todo | | |
| INV-0033 | Selection of an item in a bundle | server/network/ServerGamePacketListenerImpl.java handleBundleItemSelectedPacket | #71 | todo | | |
| INV-0034 | Disabling of crafter slots | server/network/ServerGamePacketListenerImpl.java handleContainerSlotStateChanged | #71 | done | | game::window::crafter_tests::an_empty_slot_is_turned_off_and_on, a_spectator_and_another_window_turn_nothing_off |
| INV-0035 | Beacon effects validated (kick if invalid) | server/network/ServerGamePacketListenerImpl.java handleSetBeaconPacket | #72 | done | #PRNUM | game::beacons::tests::a_choice_the_pyramid_does_not_give_or_unpaid_puts_out |
| INV-0036 | Renaming at the anvil by packet, menu still valid | server/network/ServerGamePacketListenerImpl.java handleRenameItem | #72 | done | #829 | `game::window::anvil_tests::a_name_is_bounded_filtered_and_costs_a_level`, `game::window::anvil_tests::a_rename_is_not_heard_without_the_anvil` |
| INV-0037 | Stack comparison by hash of the components sent by the client | network/HashedStack.java ActualItem.matches | #70 | todo | | |
| INV-0038 | Cyclic window ID 1-100, closing the previous menu before opening | server/level/ServerPlayer.java openMenu | #71 | done | #502 | `game::window::tests::window_ids_go_from_1_to_100`, `game::window::tests::a_second_table_is_opened_over_the_first` |
| INV-0039 | Mount inventory (horse, nautilus) with a dedicated packet | server/level/ServerPlayer.java openHorseInventory | #71 | todo | | |
| INV-0040 | Synchronization: full contents with state ID, slot, cursor, properties; cached CRC32C hashes | server/level/ServerPlayer.java sendInitialData | #71 | todo | | |
| INV-0041 | A change in an inventory slot triggers the inventory_changed criterion | server/level/ServerPlayer.java slotChanged | #71 | todo | | |
| INV-0042 | Drop from the hotbar: remote slot updated, use interrupted, attack charge reset | server/level/ServerPlayer.java drop | #71 | todo | | |
| INV-0043 | Left/right click: take, place, swap, merge, half of a stack | world/inventory/AbstractContainerMenu.java doClick | #72 | done | #404 | `inventory::menu::tests::left_and_right_clicks_take_and_put` |
| INV-0044 | Click outside the window: drop all or a single one | world/inventory/AbstractContainerMenu.java doClick | #72 | todo | | |
| INV-0045 | Shift-click repeated while the slot gives the same item again | world/inventory/AbstractContainerMenu.java doClick | #72 | done | #404 | `inventory::menu::tests::shift_click_follows_vanilla_destinations` |
| INV-0046 | Swap with the hotbar or off hand (number key, F) | world/inventory/AbstractContainerMenu.java doClick | #72 | todo | | |
| INV-0047 | Creative middle click: cloning to a max stack | world/inventory/AbstractContainerMenu.java doClick | #72 | done | #405 | `game::visibility::tests::equipment::only_a_creative_player_gets_copies` |
| INV-0048 | Drop key (one / the whole stack) | world/inventory/AbstractContainerMenu.java doClick | #72 | todo | | |
| INV-0049 | Double-click: gathering of identical stacks (two passes) | world/inventory/AbstractContainerMenu.java doClick | #72 | done | #405 | `inventory::menu::tests::a_double_click_gathers_the_incomplete_stacks_first` |
| INV-0050 | Drag distribution: equal, single or cloning, with a state machine | world/inventory/AbstractContainerMenu.java doClick | #72 | done | #405 | `inventory::menu::tests::drags_share_the_cursor` |
| INV-0051 | Items that override stacked click (bundle…) | world/inventory/AbstractContainerMenu.java tryItemClickBehaviourOverride | #72 | todo | | |
| INV-0052 | Moving a stack to a slot range (merge then empty slots) | world/inventory/AbstractContainerMenu.java moveItemStackTo | #72 | todo | | |
| INV-0053 | Differential synchronization of slots, cursor and properties; state ID on 15 bits | world/inventory/AbstractContainerMenu.java broadcastChanges | #72 | done | #1066 | `game::window::sync_tests::only_what_was_guessed_wrong_is_sent` |
| INV-0054 | Client hashes remembered to only resend divergences | world/inventory/AbstractContainerMenu.java setRemoteSlotUnsafe | #72 | todo | | |
| INV-0055 | Closing: cursor item returned to the inventory or dropped | world/inventory/AbstractContainerMenu.java removed | #72 | todo | | |
| INV-0056 | Menu validity: block present and in range | world/inventory/AbstractContainerMenu.java stillValid | #72 | done | #907, #968 | game::window::container_tests::a_chest_broken_or_left_behind_closes_and_nothing_is_doubled, game::window::tests::a_table_broken_or_left_behind_closes_the_window |
| INV-0057 | State transfer between menus sharing slots | world/inventory/AbstractContainerMenu.java transferState | #72 | done | #1066 | `game::window::sync_tests::a_click_after_a_close_compares_with_what_the_window_sent` |
| INV-0058 | Comparator signal computed from a container's contents | world/inventory/AbstractContainerMenu.java getRedstoneSignalFromContainer | #73 | done | #841 | block::redstone::tests::comparators::a_block_behind_or_behind_a_conductor_shows_how_full_it_is |
| INV-0059 | Partial removal refused if the slot forbids modification | world/inventory/Slot.java tryRemove | #75 | todo | | |
| INV-0060 | Armor slots: equippable item, size 1, curse of binding blocks removal | world/inventory/ArmorSlot.java mayPickup | #73 | done | | `inventory::menu::tests::only_what_can_be_worn_goes_in_the_armor_slots`, `inventory::menu::tests::a_binding_curse_holds_the_armor_outside_creative` |
| INV-0061 | Player inventory: 2×2 crafting, armor, off hand and shift-click rules | world/inventory/InventoryMenu.java quickMoveStack | #74 | done | #404, #894 | inventory::menu::tests::crafting_clicks_match_vanilla, inventory::menu::tests::only_what_can_be_worn_goes_in_the_armor_slots, inventory::menu::tests::shift_click_follows_vanilla_destinations |
| INV-0062 | Crafting table: recomputation of the result sent to the client | world/inventory/CraftingMenu.java slotChangedCraftingGrid | #74 | done | #487 | `inventory::menu::tests::crafting_table_clicks_match_vanilla`, `crafting::a_pickaxe_is_made_from_logs` |
| INV-0063 | Crafting table: shift-click rules and emptying on close | world/inventory/CraftingMenu.java quickMoveStack | #74 | done | #487 | `inventory::menu::tests::crafting_table_clicks_match_vanilla`, `game::window::tests::a_pickaxe_is_crafted_at_the_table_and_the_grid_given_back_on_close` |
| INV-0064 | Taking the result: consumption of ingredients, remainders (buckets), recipes and stats | world/inventory/ResultSlot.java onTake | #75 | todo | | |
| INV-0065 | Adding: stack onto the hand, off hand then the rest; damaged items into a free slot | world/entity/player/Inventory.java add | #72 | todo | | |
| INV-0066 | Item return with inventory slot packet, or drop if full | world/entity/player/Inventory.java placeItemBackInInventory | #72 | todo | | |
| INV-0067 | Pick block: selection or move to the hotbar | world/entity/player/Inventory.java pickSlot | #72 | todo | | |
| INV-0068 | Item inventory tick (maps, clock…) | world/entity/player/Inventory.java tick | #72 | todo | | |
| INV-0069 | Counting and removal by predicate (clear command) | world/entity/player/Inventory.java clearOrCountMatchingItems | #72 | todo | | |
| INV-0070 | Anvil: repair with material (25% per unit) or merging two items (+12%) | world/inventory/AnvilMenu.java createResult | #73 | done | #829 | `game::window::anvil_tests::every_work_has_the_result_and_price_of_vanilla` |
| INV-0071 | Anvil: enchantment combination, compatibility, max levels, book cost | world/inventory/AnvilMenu.java createResult | #73 | done | #829 | `game::window::anvil_tests::every_work_has_the_result_and_price_of_vanilla` |
| INV-0072 | Anvil: renaming, filtering, max length 50 | world/inventory/AnvilMenu.java setItemName | #73 | done | #829 | `game::window::anvil_tests::a_name_is_bounded_filtered_and_costs_a_level` |
| INV-0073 | Anvil: cumulative cost (repair_cost) doubled, "too expensive" at 40 | world/inventory/AnvilMenu.java createResult | #73 | done | #829 | `game::window::anvil_tests::every_work_has_the_result_and_price_of_vanilla` |
| INV-0074 | Anvil: XP taken, anvil wear at 12%, sounds | world/inventory/AnvilMenu.java onTake | #73 | done | #829 | `game::window::anvil_tests::a_taking_uses_the_inputs_and_the_levels`, `game::window::anvil_tests::a_taking_may_wear_the_block_until_it_breaks` |
| INV-0075 | Combination menus: recomputed result, shift-click, emptying on close | world/inventory/ItemCombinerMenu.java quickMoveStack | #74 | todo | | |
| INV-0076 | Grindstone: removal of non-curse enchantments, +5% repair, XP given back | world/inventory/GrindstoneMenu.java computeResult | #74 | done | #794 | `game::window::grindstone_tests::every_result_is_what_vanilla_computes`, `game::window::grindstone_tests::taking_uses_both_inputs_and_gives_their_experience` |
| INV-0077 | Enchanting table: bookshelves, per-player seed, 3 offers and clue | world/inventory/EnchantmentMenu.java slotsChanged | #74 | done | #833 | `game::window::enchanting_tests::bookshelves_two_blocks_away_count_unless_something_is_between`, `inventory::menu::enchanting::tests::every_offer_is_what_vanillas_classes_compute` |
| INV-0078 | Enchanting table: payment in lapis and levels, enchanted book, new seed | world/inventory/EnchantmentMenu.java clickMenuButton | #74 | done | #833 | `game::window::enchanting_tests::an_offer_costs_its_place_and_needs_the_levels_shown`, `game::window::enchanting_tests::a_book_becomes_an_enchanted_book` |
| INV-0079 | Smithing table: template, base, addition; recipe error signal | world/inventory/SmithingMenu.java createResult | #75 | done | #760 | `game::window::smithing_tests::each_input_takes_only_what_a_recipe_has_there`, `game::window::smithing_tests::a_trim_is_made_once_and_the_same_one_is_an_error` |
| INV-0080 | Stonecutter: list of recipes according to the input and selection by button | world/inventory/StonecutterMenu.java clickMenuButton | #75 | done | #748 | `game::window::stonecutter_tests::a_button_gives_the_result_and_taking_it_uses_one_input`, `game::window::stonecutter_tests::a_button_without_a_recipe_or_a_window_changes_nothing` |
| INV-0081 | Loom: patterns, limit of 6 layers, pattern items | world/inventory/LoomMenu.java slotsChanged | #75 | done | #771 | `game::window::loom_tests::a_pattern_item_gives_its_pattern_and_stays`, `game::window::loom_tests::a_button_without_a_pattern_or_past_six_layers_is_ignored` |
| INV-0082 | Cartography table: enlarge, lock, duplicate a map | world/inventory/CartographyTableMenu.java setupResultSlot | #73 | done | #905 | `inventory::menu::tests::cartography_clicks_match_vanilla`, `game::window::cartography_tests::every_way_of_taking_draws_up_the_map` |
| INV-0083 | Furnace / blast furnace / smoker: slots, fuel, synced progress | world/inventory/AbstractFurnaceMenu.java quickMoveStack | #73 | done | #557 | those_who_look_see_the_furnace_work, each_furnace_opens_its_menu_with_its_values |
| INV-0084 | Automatic placement from the recipe book into the furnace | world/inventory/AbstractFurnaceMenu.java handlePlacement | #73 | todo | | |
| INV-0085 | Furnace result: XP and stats on taking | world/inventory/FurnaceResultSlot.java checkTakeAchievements | #74 | wip | #557 | taking_the_result_gives_its_experience_once (missing: no statistics) |
| INV-0086 | Brewing stand: potion, reagent and fuel slots, and brewing criterion | world/inventory/BrewingStandMenu.java quickMoveStack | #73 | wip | #822 | `game::furnaces::brewing_menu_tests::the_slots_take_only_what_is_theirs`, `game::furnaces::brewing_menu_tests::shift_clicks_put_each_item_in_its_slot` (missing: no advancement for a potion taken) |
| INV-0087 | Beacon: payment, effect choice validated against the pyramid level | world/inventory/BeaconMenu.java updateEffects | #73 | done | #PRNUM | game::beacons::tests::the_choice_is_paid_saved_and_told |
| INV-0088 | Trading: offer selection and automatic filling of payments | world/inventory/MerchantMenu.java tryMoveItems | #75 | todo | | |
| INV-0089 | Trading: payments returned on close | world/inventory/MerchantMenu.java removed | #75 | todo | | |
| INV-0090 | Trading: result computed with both payment orders | world/inventory/MerchantContainer.java updateSellItem | #75 | todo | | |
| INV-0091 | Trading: transaction, villager XP, statistic | world/inventory/MerchantResultSlot.java onTake | #75 | todo | | |
| INV-0092 | Crafter: slots that can be disabled, result preview | world/inventory/CrafterMenu.java setSlotState | #74 | done | | game::window::crafter_tests::what_the_grid_would_make_is_shown_and_cannot_be_taken |
| INV-0093 | Lectern: page change, jump and book removal (if allowed) | world/inventory/LecternMenu.java clickMenuButton | #75 | done | #1146 | game::lectern::tests |
| INV-0094 | Recipe placement: removal of the old grid and ghost recipes | world/inventory/AbstractCraftingMenu.java handlePlacement | #73 | done | #1045 | `game::recipes::tests::a_recipe_with_things_missing_is_shown_as_a_ghost` |
| INV-0095 | Shulker: forbidden to put other containers in it | world/inventory/ShulkerBoxSlot.java mayPlace | #75 | done | #979 | game::window::shulker_tests::no_shulker_box_goes_into_a_shulker_box |
| INV-0096 | Ender chest per player, linked to the opened block | world/inventory/PlayerEnderChestContainer.java stillValid | #75 | done | #968 | game::window::ender_tests::what_is_put_in_follows_the_player_from_chest_to_chest, `game::window::ender_tests::a_broken_chest_shuts_the_window_and_the_player_keeps_everything` |
| INV-0097 | Chests with 1-6 rows, opening/closing signaled to the container | world/inventory/ChestMenu.java removed | #73 | wip | #968 | game::window::opener_tests::the_lid_of_a_chest_follows_the_count_of_those_who_look (missing: only the menus of 3 and 6 rows) |
| INV-0098 | Recipe placement from the book: fill the grid, max quantity, ghost recipe if impossible | recipebook/ServerPlaceRecipe.java placeRecipe | #70 | done | #1045 | `inventory::menu::place::tests::shift_lays_as_many_as_can_be_made` |
| INV-0099 | Placement refused if the grid cannot be emptied without loss | recipebook/ServerPlaceRecipe.java testClearGrid | #70 | done | #1045 | `inventory::menu::place::tests::a_grid_which_cannot_be_emptied_stays_in_survival_and_drops_in_creative` |
| INV-0100 | Slot argument: named range reduced to a single slot | commands/arguments/SlotArgument.java parse | #70 | todo | | |
| INV-0101 | Slot source argument: named range, reference or inline definition | commands/arguments/SlotSourceArgument.java parse | #70 | todo | | |
| INV-0102 | Mount menu: closed if dead, inventory replaced or out of interaction range | world/inventory/AbstractMountInventoryMenu.java stillValid | #73 | todo | | |
| INV-0103 | Mount menu: shift-click order (armor, saddle, chest, then player inventory) | world/inventory/AbstractMountInventoryMenu.java quickMoveStack | #73 | todo | | |
| INV-0104 | Horse and llama: saddle and armor slots active according to entity tags, variable 3-row chest | world/inventory/HorseInventoryMenu.java HorseInventoryMenu | #74 | todo | | |
| INV-0105 | Nautilus menu: dedicated saddle and armor slots | world/inventory/NautilusInventoryMenu.java NautilusInventoryMenu | #75 | todo | | |
| INV-0106 | 3×3 dispenser/dropper grid with shift-click | world/inventory/DispenserMenu.java quickMoveStack | #74 | done | #945 | game::window::container_tests::no_click_on_a_dropper_makes_or_loses_an_item |
| INV-0107 | 5-slot hopper menu with opening and closing signaled | world/inventory/HopperMenu.java removed | #74 | done | #907, #939 | game::window::container_tests::a_hopper_opens_as_a_menu_of_five_slots, game::window::opener_tests::a_hopper_is_silent_and_counts_nobody |
| INV-0108 | Jukebox with a 27-slot inventory with synced playback position | world/inventory/JukeboxMenu.java getPlayingNextPos | #74 | todo | | |
| INV-0109 | Crafter: result in a fake slot that cannot be taken, recomputed on each change, disabled slots refusing deposits | world/inventory/CrafterMenu.java refreshRecipeResult | #74 | done | | game::window::crafter_tests::what_the_grid_would_make_is_shown_and_cannot_be_taken, nothing_goes_by_hand_into_a_slot_turned_off |
| INV-0110 | Furnaces: shift-click to the ingredient slot if smeltable, otherwise fuel if it has the cooking_fuel component | world/inventory/AbstractFurnaceMenu.java quickMoveStack | #73 | done | #557 | a_shift_click_sends_each_item_where_it_is_used |
| INV-0111 | Fuel slot: empty bucket accepted, limited to 1 | world/inventory/FurnaceFuelSlot.java getMaxStackSize | #74 | done | #557 | the_fuel_slot_takes_one_bucket_and_the_result_slot_nothing |
| INV-0112 | Brewing stand: shift-click routing (brewing_fuel fuel, reagent, potion) and advancement on taking a potion | world/inventory/BrewingStandMenu.java quickMoveStack | #73 | wip | #822 | `game::furnaces::brewing_menu_tests::shift_clicks_put_each_item_in_its_slot` (missing: no advancement for a potion taken) |
| INV-0113 | Beacon: a single payment item, dropped when the menu closes | world/inventory/BeaconMenu.java removed | #73 | done | #PRNUM | game::beacons::tests::what_is_no_payment_stays_out_and_a_payment_left_is_thrown |
| INV-0114 | Smithing: recipe consuming one of each input, sound and unlocked recipe | world/inventory/SmithingMenu.java onTake | #75 | wip | #894 | game::window::smithing_tests (missing: no recipe is unlocked) |
| INV-0115 | Combination menus: validity tied to the block and to the range of 4 | world/inventory/ItemCombinerMenu.java stillValid | #74 | wip | #894 | game::window::tests::a_window_stays_open_4_blocks_past_the_reach (missing: no test closes an anvil or a smithing table left behind) |
| INV-0116 | Cartography: enlargement refused if locked, at scale 4 or not extendable | world/inventory/CartographyTableMenu.java setupResultSlot | #73 | done | #905 | `game::window::cartography_tests::an_empty_map_copies_and_the_widest_is_not_widened`, `game::window::cartography_tests::a_pane_gives_a_locked_copy_which_nothing_more_is_done_to` |
| INV-0117 | Cartography: consumption of both inputs and only one sound per tick | world/inventory/CartographyTableMenu.java onTake | #73 | done | #905 | `game::window::cartography_tests::every_way_of_taking_draws_up_the_map` |
| INV-0118 | Grindstone: XP equal to half, rounded, of the minimum costs of the enchantments plus a random part | world/inventory/GrindstoneMenu.java getExperienceAmount | #74 | done | #794 | `game::window::grindstone_tests::taking_uses_both_inputs_and_gives_their_experience`, `game::window::grindstone_tests::a_repair_without_enchantments_gives_no_experience` |
| INV-0119 | Grindstone: identical non-damageable stackables merged in pairs, curses kept | world/inventory/GrindstoneMenu.java mergeItems | #74 | done | #794 | `game::window::grindstone_tests::every_result_is_what_vanilla_computes` |
| INV-0120 | Grindstone: emptied enchanted book converted back into a book and repair cost recomputed | world/inventory/GrindstoneMenu.java removeNonCursesFrom | #74 | done | #794 | `game::window::grindstone_tests::every_result_is_what_vanilla_computes` |
| INV-0121 | Loom: single pattern auto-selected, selection kept between lists, buttons validated | world/inventory/LoomMenu.java slotsChanged | #75 | done | #771 | `game::window::loom_tests::the_choice_follows_the_pattern_it_names`, `game::window::loom_tests::a_button_adds_a_layer_and_taking_uses_the_banner_and_the_dye` |
| INV-0122 | Stonecutter: selection reset only if the item type changes, sound limited to one per tick | world/inventory/StonecutterMenu.java setupRecipeList | #75 | done | #748 | `game::window::stonecutter_tests::only_another_item_loses_the_choice`, `game::window::stonecutter_tests::a_button_gives_the_result_and_taking_it_uses_one_input` |
| INV-0123 | Trading: payment items thrown if the player is dead or disconnected | world/inventory/MerchantMenu.java removed | #75 | todo | | |
| INV-0124 | Trading: no pickup by double-click | world/inventory/MerchantMenu.java canTakeItemForPickAll | #75 | todo | | |
| INV-0125 | Recipe remainders put back into the grid, otherwise inventory, otherwise dropped | world/inventory/ResultSlot.java onTake | #75 | done | #476 | `inventory::menu::tests::crafting_clicks_match_vanilla`, `game::crafting_tests::a_remainder_with_no_room_is_thrown` |
| INV-0126 | 2×2 craft result: surplus dropped after shift-click | world/inventory/InventoryMenu.java quickMoveStack | #74 | done | #476 | `game::crafting_tests::a_crafted_stack_that_does_not_fit_is_thrown`, `game::crafting_tests::what_does_not_fit_of_a_crafted_stack_is_not_thrown_by_hand` |
| INV-0127 | Slot names (container, hotbar, inventory, enderchest, mob, horse, armor, weapon, cursor, crafting) with * wildcards | world/inventory/SlotRanges.java SlotRanges | #75 | todo | | |
