{-# LANGUAGE MagicHash #-}

import Control.Monad (forM_, unless)
import Data.Array.Base (UArray (..), listArray)
import Data.Bits
import GHC.Int
import GHC.Prim
import GHC.Word

{- | Keep the first vector live across both operations. Each inactive lane
must retain its original value, even if the operation would change it.
-}
merging :: IO ()
merging = do
    let d :: [Int32] -> Int32X16#
        d xs = case listArray (0 :: Int, 15) xs of
            UArray _ _ _ a -> indexInt32ArrayAsInt32X16# a 0#
        w :: [Int16] -> Int16X32#
        w xs = case listArray (0 :: Int, 31) xs of
            UArray _ _ _ a -> indexInt16ArrayAsInt16X32# a 0#
        xs = minBound : maxBound : [101 .. 132]
        ys = maxBound : minBound : cycle [-1, 200]
        as = minBound : maxBound : [301 .. 332]
        bs = maxBound : minBound : cycle [-1, 400]
        x = d xs
        y = d ys
        a = w as
        b = w bs
    forM_ [0, 0xaaaa, 0xaaaaaaaa, 0x55555555, maxBound] $ \m@(W# k) -> do
        let merge :: (a -> a -> a) -> [a] -> [a] -> [a]
            merge op = zipWith3 (\i u v -> if testBit m i then op u v else u) [0 ..]
            check op ok = unless ok (fail (op ++ " mask " ++ show m))
            checkD op want got = check op (W# (vpcmpeqd# got (d want)) == 0xffff)
            checkW op want got = check op (W# (vpcmpeqw# got (w want)) == 0xffffffff)
        checkD "minsdk" (merge min xs ys) (vpminsdk# k x y)
        checkD "maxsdk" (merge max xs ys) (vpmaxsdk# k x y)
        checkW "minswk" (merge min as bs) (vpminswk# k a b)
        checkW "maxswk" (merge max as bs) (vpmaxswk# k a b)

{- | An active zero has a full lane width of leading zeros.
An inactive zero must produce zero instead.
-}
zeroing :: IO ()
zeroing = do
    let d :: [Word32] -> Word32X16#
        d xs = case listArray (0 :: Int, 15) xs of
            UArray _ _ _ a -> indexWord32ArrayAsWord32X16# a 0#
        q :: [Word64] -> Word64X8#
        q xs = case listArray (0 :: Int, 7) xs of
            UArray _ _ _ a -> indexWord64ArrayAsWord64X8# a 0#
        xs = [0, 0, 1, 7, 0x8000000000000000, 0x101, maxBound, 3]
        ys = cycle [0, 0, 1, 7, 0x80000000, 0x101, maxBound, 3]
    forM_ [0, 0x8081, 0x1042, maxBound] $ \m@(W# k) -> do
        let masked :: (Num a) => (a -> Int) -> [a] -> [a]
            masked op = zipWith (\i x -> if testBit m i then fromIntegral (op x) else 0) [0 ..]
            check op ok = unless ok (fail (op ++ " mask " ++ show m))
            checkQ op want got = check op (W# (vpcmpuq# got (q want) 0#) == 0xff)
            checkD op want got = check op (W# (vpcmpud# got (d want) 0#) == 0xffff)
        checkQ "popcntqz" (masked popCount xs) (vpopcntqz# k (q xs))
        checkQ "lzcntqz" (masked countLeadingZeros xs) (vplzcntqz# k (q xs))
        checkD "lzcntdz" (masked countLeadingZeros ys) (vplzcntdz# k (d ys))

-- | Compare merging and zero masking with their scalar results.
main :: IO ()
main = merging >> zeroing
