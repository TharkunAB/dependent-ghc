-- Keep an ordinary unfolding for triple.
{-# OPTIONS_GHC -fno-worker-wrapper #-}

module Provider (arg, triple, pairs) where

-- The argument names in the unfoldings must not capture either use of arg.
{-# NOINLINE arg #-}
arg :: Int
arg = 13

triple :: Int -> Int -> (Int, Int, Int)
triple fresh second = (fresh, second, arg)

{-# INLINE pairs #-}
pairs :: Int -> [Int] -> [(Int, Int)]
pairs fresh = map (\arg -> (fresh, arg))
