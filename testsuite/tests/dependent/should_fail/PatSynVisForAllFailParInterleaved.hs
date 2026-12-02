{-# LANGUAGE GADTs #-}
{-# LANGUAGE PatternSynonyms #-}
{-# LANGUAGE RequiredTypeArguments #-}
module PatSynVisForAllFailParInterleaved where

data T a where
  MkT :: forall a -> Int -> a -> T a

-- Parentheses around the body type must not bypass the interleaved check.
pattern R :: () => () => (Int -> forall a -> a -> T a)
pattern R n a x = MkT a n x
