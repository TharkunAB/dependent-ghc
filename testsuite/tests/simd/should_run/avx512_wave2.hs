{-# LANGUAGE MagicHash #-}

import Control.Monad (forM_, unless)
import Data.Array.Base (UArray (..), listArray)
import Data.Bits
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

-- | Check each direction independently with lanes numbered from one.
compact :: IO ()
compact = forM_ [0, 0x8000000000000001, 0x80000001, maxBound] $ \m@(W# k) -> do
    let packed n = [i + 1 | i <- [0 .. n - 1], testBit m i] ++ repeat 0
        expanded = [if testBit m i then popCount (m .&. (bit i - 1)) + 1 else 0 | i <- [0 .. 63]]
        b = bytes [1 .. 64]
        w = words16 [1 .. 32]
        check op ok = unless ok (fail (op ++ " mask " ++ show m))
        checkB op xs v = check op (W# (vpcmpub# v (bytes (map fromIntegral xs)) 0#) == maxBound)
        checkW op xs v = check op (W# (vpcmpuw# v (words16 (map fromIntegral xs)) 0#) == 0xffffffff)
    checkB "compressb" (packed 64) (vpcompressb# k b)
    checkB "expandb" expanded (vpexpandb# k b)
    checkW "compressw" (packed 32) (vpcompressw# k w)
    checkW "expandw" expanded (vpexpandw# k w)

-- | Use distinct source words. Reduce each shift count modulo the lane width.
funnels :: IO ()
funnels = do
    let left x y k = (x `shiftL` n) .|. (y `shiftR` (w - n))
          where
            w = finiteBitSize x
            n = fromIntegral k `mod` w
        right x y k = (x `shiftR` n) .|. (y `shiftL` (w - n))
          where
            w = finiteBitSize x
            n = fromIntegral k `mod` w
        q :: [Word64] -> Word64X8#
        q xs = case listArray (0 :: Int, 7) xs of
            UArray _ _ _ a -> indexWord64ArrayAsWord64X8# a 0#
        d :: [Word32] -> Word32X16#
        d xs = case listArray (0 :: Int, 15) xs of
            UArray _ _ _ a -> indexWord32ArrayAsWord32X16# a 0#
        xs = [0x81abcdef76543210 ..]
        ys = [0x6a70001012345679 ..]
        ns = [0, 1, 31, 32, 63, 64, 65, maxBound]
        as = [0x81234567 ..]
        bs = [0x73450001 ..]
        ms = cycle [0, 1, 15, 16, 31, 32, 33, maxBound]
        checkQ op want got = unless (W# (vpcmpuq# got (q want) 0#) == 0xff) (fail op)
        checkD op want got = unless (W# (vpcmpud# got (d want) 0#) == 0xffff) (fail op)
    checkQ "shldvq" (zipWith3 left xs ys ns) (vpshldvq# (q xs) (q ys) (q ns))
    checkQ "shrdvq" (zipWith3 right xs ys ns) (vpshrdvq# (q xs) (q ys) (q ns))
    checkD "shldvd" (zipWith3 left as bs ms) (vpshldvd# (d as) (d bs) (d ms))
    checkD "shrdvd" (zipWith3 right as bs ms) (vpshrdvd# (d as) (d bs) (d ms))

-- | Repeat one block in the byte order of FIPS 197, Appendix B.
block :: Integer -> Word64X8#
block n = bitcastWord8X64ToWord64X8# (bytes octets)
  where
    octets = cycle [fromIntegral (n `shiftR` s) | s <- [120, 112 .. 0]]

-- | Use the AES-128 round keys from FIPS 197, Appendix A.1.
aes :: IO ()
aes = do
    let plain = block 0x3243f6a8885a308d313198a2e0370734
        cipher = block 0x3925841d02dc09fbdc118597196a0b32
        first = block 0x2b7e151628aed2a6abf7158809cf4f3c
        keys =
            [ 0xa0fafe1788542cb123a339392a6c7605
            , 0xf2c295f27a96b9435935807a7359f67f
            , 0x3d80477d4716fe3e1e237e446d7a883b
            , 0xef44a541a8525b7fb671253bdb0bad00
            , 0xd4d1c6f87c839d87caf2b8bc11f915bc
            , 0x6d88a37a110b3efddbf98641ca0093fd
            , 0x4e54f70e5f5fc9f384a64fb24ea6dc4f
            , 0xead27321b58dbad2312bf5607f8d292f
            , 0xac7766f319fadc2128d12941575c006e
            ]
        final = block 0xd014f9a8c9ee2589e13f0cc8b6630ca6
        enc, dec :: Word64X8# -> [Integer] -> Word64X8#
        enc s [] = vaesenclast# s final
        enc s (k : ks) = enc (vaesenc# s (block k)) ks
        -- AESDEC needs InvMixColumns on each intermediate key.
        -- With zero keys these two rounds cancel SubBytes and ShiftRows.
        zero = block 0
        invMix :: Word64X8# -> Word64X8#
        invMix k = vaesdec# (vaesenclast# k zero) zero
        dec s [] = vaesdeclast# s first
        dec s (k : ks) = dec (vaesdec# s (invMix (block k))) ks
        encrypted = enc (xorWord64X8# plain first) keys
        decrypted = dec (xorWord64X8# encrypted final) (reverse keys)
    unless (W# (vpcmpuq# encrypted cipher 0#) == 0xff) (fail "AES-128 encryption")
    unless (W# (vpcmpuq# decrypted plain 0#) == 0xff) (fail "AES-128 decryption")

-- | Check compact and expanded lanes, funnel shifts and all four AES rounds.
main :: IO ()
main = compact >> funnels >> aes
