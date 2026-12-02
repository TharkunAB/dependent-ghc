{-# LANGUAGE ExplicitNamespaces #-}
{-# LANGUAGE GADTs #-}
{-# LANGUAGE PatternSynonyms #-}
{-# LANGUAGE RequiredTypeArguments #-}

module PatSynVisForAllThLib where

data T a where
  MkT :: forall a -> a -> T a

pattern P :: forall a -> a -> T a
pattern P a x = MkT a x

data Some where
  MkSome :: forall a -> Show a => a -> Some

pattern Ex :: forall. () => forall a -> Show a => a -> Some
pattern Ex a v = MkSome a v

data U a b where
  MkU :: forall a. forall b -> (a, b) -> U a b

data Pair a where
  MkPair :: forall a -> forall b -> Show b => a -> b -> Pair a

pattern QLib :: forall a. forall b -> (a, b) -> U a b
pattern QLib b p = MkU b p

pattern BothNoReqLib :: forall a -> () => forall b -> Show b => a -> b -> Pair a
pattern BothNoReqLib a b x y = MkPair a b x y
