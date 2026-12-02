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
