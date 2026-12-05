{-# LANGUAGE GADTs, PatternSynonyms, RequiredTypeArguments #-}
module PatSynVisForAllLateContext where

data T a where
  MkT :: forall a -> Show a => Int -> a -> T a

pattern Context :: Int -> forall a -> Show a => a -> T a
pattern Context n a x = MkT a n x
