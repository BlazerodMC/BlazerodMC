# Parity: Light

| ID | Description | Source | Issue | Status | PR | Test |
|---|---|---|---|---|---|---|
| LUM-0001 | Block light: propagation by emission and attenuation | world/level/lighting/BlockLightEngine.java propagateIncrease | #21 | done | #344 | `light_vectors::light_matches_vanilla` |
| LUM-0002 | Block light: removal and re-propagation | world/level/lighting/BlockLightEngine.java propagateDecrease | #21 | done | #344 | `light_vectors::light_matches_vanilla` |
| LUM-0003 | Sky light: column below the lowest source and incremental update | world/level/lighting/SkyLightEngine.java checkNode | #22 | done | #363 | `light_vectors::light_matches_vanilla` |
| LUM-0004 | Propagation through empty sections | world/level/lighting/SkyLightEngine.java propagateFromEmptySections | #22 | done | #363 | `light_vectors::light_matches_vanilla` |
| LUM-0005 | Computation of sky sources per column | world/level/lighting/ChunkSkyLightSources.java findLowestSourceY | #22 | done | #363 | `sky_light::updating_sources_only_looks_at_the_contacts_of_the_block` |
| LUM-0006 | Light occlusion by face shapes (slabs, stairs) | world/level/lighting/LightEngine.java shapeOccludes | #21 | done | #344 | `light_vectors::light_matches_vanilla` |
| LUM-0007 | Decreases processed before increases | world/level/lighting/LightEngine.java runLightUpdates | #21 | done | #344 | `light_vectors::light_matches_vanilla` |
| LUM-0008 | Light sections created around non-empty sections, including one above and below the world (except in unloaded columns, see `docs/ARCHITECTURE.md`) | world/level/lighting/LayerLightSectionStorage.java updateSectionStatus | #22 | done | #425 | `light_vectors::light_matches_vanilla` |
| LUM-0009 | Lighting of a chunk at generation before sending | server/level/ThreadedLevelLightEngine.java lightChunk | #22 | done | #425 | `light::tests::wanted_chunks_come_lit_and_are_sendable_once_their_neighbors_are` |
| LUM-0010 | Light computed off the main thread in ordered batches | server/level/ThreadedLevelLightEngine.java tryScheduleUpdate | #22 | done | #459 | `wanted_chunks_come_lit_and_are_sendable_once_their_neighbors_are`, `a_block_written_by_the_tick_is_lit_and_stays_so` |
| LUM-0011 | Day and night for game rules deduced from sky darkening | world/level/Level.java isBrightOutside | #37 | done |  | `game::weather::tests::a_storm_is_dark_enough_to_sleep_by_day_where_rain_is_not` |
| LUM-0012 | A block change relights when its light properties differ (emission, dampening, shape) | world/level/chunk/LevelChunk.java setBlockState | #22 | done | #459 | `light_store::block_changes_give_the_light_of_the_new_world` |
| LUM-0013 | `light_update` of changed sections, only to the players at the edge of whom the chunk is | server/level/ChunkHolder.java broadcastChanges | #22 | done | #459 | `game::blocks::tests::a_light_change_is_only_told_to_those_at_the_edge_of_whom_it_is` |
