{-# LANGUAGE GADTs #-}
{-# LANGUAGE PatternSynonyms #-}
{-# LANGUAGE RequiredTypeArguments #-}

module PatSynVisForAllFailInterleaved where

data T a where
  MkT :: forall a -> Int -> a -> T a

-- Visible forall after a term argument is rejected.
pattern R :: Int -> forall a -> a -> T a
pattern R n a x = MkT a n x
