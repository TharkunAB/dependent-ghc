{-# LANGUAGE MagicHash #-}

import Control.Monad (unless)
import Data.Array.Base (UArray (..), listArray)
import Data.Bits (bit)
import GHC.Prim
import GHC.Word

-- | Load the lanes in list order.
bytes :: [Word8] -> Word8X64#
bytes xs = case listArray (0 :: Int, 63) xs of
    UArray _ _ _ a -> indexWord8ArrayAsWord8X64# a 0#

-- | Load the lanes in list order.
words16 :: [Word16] -> Word16X32#
words16 xs = case listArray (0 :: Int, 31) xs of
    UArray _ _ _ a -> indexWord16ArrayAsWord16X32# a 0#

-- | Check all eight rows of the truth table in each byte.
logic :: IO ()
logic = do
    let fill n = broadcastWord8X64# (wordToWord8# n)
        a = fill 0xf0##
        b = fill 0xcc##
        c = fill 0xaa##
        qa = bitcastWord8X64ToWord64X8# a
        qb = bitcastWord8X64ToWord64X8# b
        qc = bitcastWord8X64ToWord64X8# c
        da = bitcastWord8X64ToWord32X16# a
        db = bitcastWord8X64ToWord32X16# b
        dc = bitcastWord8X64ToWord32X16# c
        check n v =
            unless (W# (vpcmpub# v (fill n) 0#) == maxBound) $
                fail ("ternary logic " ++ show (W# n))
    check 0xf8## (bitcastWord64X8ToWord8X64# (vpternlogq# qa qb qc 0xf8#))
    check 0x80## (bitcastWord64X8ToWord8X64# (vpternlogq# qa qb qc 0x80#))
    check 0x96## (bitcastWord64X8ToWord8X64# (vpternlogq# qa qb qc 0x96#))
    check 0xca## (bitcastWord64X8ToWord8X64# (vpternlogq# qa qb qc 0xca#))
    check 0xca## (bitcastWord32X16ToWord8X64# (vpternlogd# da db dc 0xca#))
    check 0xe8## (bitcastWord32X16ToWord8X64# (vpternlogd# da db dc 0xe8#))

-- | Set a bit for each earlier lane with the same value.
conflicts :: IO ()
conflicts = do
    let xs = [7, 7, 1, 7, 1, 2, 7, 1, 0, 1, 7, 2, 2, 7, 1, 7] :: [Word32]
        masks = [sum [bit j | (j, y) <- zip [0 ..] (take i xs), y == x] | (i, x) <- zip [0 ..] xs]
        d :: [Word32] -> Word32X16#
        d ys = case listArray (0 :: Int, 15) ys of
            UArray _ _ _ a -> indexWord32ArrayAsWord32X16# a 0#
        q :: [Word32] -> Word64X8#
        q ys = case listArray (0 :: Int, 7) (map fromIntegral ys :: [Word64]) of
            UArray _ _ _ a -> indexWord64ArrayAsWord64X8# a 0#
    unless (W# (vpcmpud# (vpconflictd# (d xs)) (d masks) 0#) == 0xffff) (fail "conflictd")
    unless (W# (vpcmpuq# (vpconflictq# (q xs)) (q masks) 0#) == 0xff) (fail "conflictq")
    let v = bitcastWord32X16ToWord64X8# (d xs)
    unless (W# (vpcmpuq# (vpopcntq# v) (popCntWord64X8# v) 0#) == 0xff) (fail "popcntq")

-- | Keep the indices and both tables live across the first permute.
permutes :: IO ()
permutes = do
    let i = bytes (cycle [0, 63, 64, 127, 128, 191, 192, 255])
        x = bytes [1 .. 64]
        y = bytes [65 .. 128]
        a = bytes (cycle [1, 64, 65, 128])
        b = bytes (cycle [65, 128, 1, 64])
    unless (W# (vpcmpub# (vpermt2b# x i y) a 0#) == maxBound) (fail "permt2b")
    unless (W# (vpcmpub# (vpermt2b# y i x) b 0#) == maxBound) (fail "permt2b reuse")
    let j = words16 (cycle [0, 31, 32, 63, 64, 95, 96, 65535])
        u = words16 [1001 .. 1032]
        v = words16 [1033 .. 1064]
        c = words16 (cycle [1001, 1032, 1033, 1064])
        d = words16 (cycle [1033, 1064, 1001, 1032])
    unless (W# (vpcmpuw# (vpermt2w# u j v) c 0#) == 0xffffffff) (fail "permt2w")
    unless (W# (vpcmpuw# (vpermt2w# v j u) d 0#) == 0xffffffff) (fail "permt2w reuse")

-- | Check the high mask bits and the FIPS 197 multiplication and S-box examples.
main :: IO ()
main = do
    logic
    conflicts
    permutes
    let high = broadcastWord64X8# (wordToWord64# 0x8000000000000000##)
        indices = bytes (63 : replicate 14 0 ++ repeat 63)
    unless (W# (vpshufbitqmb# high indices) == 0xffffffffffff8001) (fail "shufbitqmb")
    let x = bytes (repeat 0x57)
        y = bytes (repeat 0x83)
        product = vgf2p8mulb# x y
        rows = bytes (cycle [0xf8, 0x7c, 0x3e, 0x1f, 0x8f, 0xc7, 0xe3, 0xf1])
        sbox = vgf2p8affineinvqb# (bytes (cycle [0, 1, 0x53])) rows 0x63#
    unless (W# (vpcmpub# product (bytes (repeat 0xc1)) 0#) == maxBound) (fail "gf2p8mulb")
    unless (W# (vpcmpub# sbox (bytes (cycle [0x63, 0x7c, 0xed])) 0#) == maxBound) (fail "gf2p8affineinvqb")
