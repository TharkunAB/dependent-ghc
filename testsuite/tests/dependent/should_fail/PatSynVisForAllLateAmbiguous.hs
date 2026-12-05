{-# LANGUAGE GADTs, PatternSynonyms, RequiredTypeArguments #-}
module PatSynVisForAllLateAmbiguous where

data T where
  MkT :: forall a -> Int -> a -> T

pattern Ambiguous :: Int -> forall a -> a -> T
pattern Ambiguous n a x = MkT a n x
