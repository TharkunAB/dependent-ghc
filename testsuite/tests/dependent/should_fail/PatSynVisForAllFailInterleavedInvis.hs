{-# LANGUAGE GADTs #-}
{-# LANGUAGE PatternSynonyms #-}
{-# LANGUAGE RequiredTypeArguments #-}

module PatSynVisForAllFailInterleavedInvis where

data T a b where
  MkT :: Int -> forall a. forall b -> a -> b -> T a b

-- Visible forall after a term argument hidden behind an invisible forall is rejected.
pattern R :: Int -> forall a. forall b -> a -> b -> T a b
pattern R n b x y = MkT n b x y
