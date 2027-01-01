//! `NetherFortressPieces`: the parts of a nether fortress.
//!
//! The blocks of a part are written by `place` in `fortress/place.rs`:
//! `place(piece: &Piece, part: &mut Part, placing: &mut Placing)`, places being within the
//! piece as `Piece::world_pos` turns them.

/// One part of a fortress, with what was drawn for it and what it has made. Widths,
/// heights and depths are of the part before it is turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// `NeBS`, 5 x 10 x 19.
    BridgeStraight,
    /// `NeBCr`, 19 x 10 x 19. `NeStart`, the part everything starts from, is one too.
    BridgeCrossing { start: bool },
    /// `NeRC`, 7 x 9 x 7.
    RoomCrossing,
    /// `NeSR`, 7 x 11 x 7.
    StairsRoom,
    /// `NeMT`, 7 x 8 x 9, with the spawner of blazes. `spawner` once it is set (`Mob`).
    MonsterThrone { spawner: bool },
    /// `NeCE`, 13 x 14 x 13.
    CastleEntrance,
    /// `NeSC`, 5 x 7 x 5.
    SmallCorridor,
    /// `NeSCSC`, 5 x 7 x 5.
    SmallCorridorCrossing,
    /// `NeSCRT`, 5 x 7 x 5. `chest` while it still has one to make (`Chest`).
    RightTurn { chest: bool },
    /// `NeSCLT`, 5 x 7 x 5. As `RightTurn`.
    LeftTurn { chest: bool },
    /// `NeCCS`, 5 x 14 x 10.
    CorridorStairs,
    /// `NeCTB`, 9 x 7 x 9.
    TBalcony,
    /// `NeCSR`, 13 x 14 x 13, with the nether wart.
    StalkRoom,
    /// `NeBEF`, 5 x 10 x 8: a broken end, drawn from its own `seed`.
    EndFiller { seed: i32 },
}
