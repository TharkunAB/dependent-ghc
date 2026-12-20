{-# LANGUAGE AllowAmbiguousTypes, DependentTypes, TypeFamilies, UndecidableInstances #-}
-- Equations of open families that give a type constructor in a harmless way.
module TotalityLargeProjectionOpen where

import Data.Kind (Type)

newtype ReaderT r (m :: Type -> Type) a = ReaderT (r -> m a)

-- The pattern is a type constructor, so it is as large as m.
type family Spec (m :: Type -> Type) a
type instance Spec (ReaderT r m) a = r -> Spec m a
type instance Spec (Either e) a = Either e a

{-# TOTAL askSpec #-}
askSpec :: Spec (ReaderT r m) a -> r -> Spec m a
askSpec f r = f r

{-# TOTAL readerEither #-}
readerEither :: (r -> Either e a) -> Spec (ReaderT r (Either e)) a
readerEither f = f

-- hom is an argument of the family, so `C hom a` only has to match it.
data C (hom :: Type -> Type -> Type) (a :: Type)
type family HomG (hom :: Type -> Type -> Type) (a :: Type) (b :: Type)
type instance HomG hom (C hom a) b = hom a b

{-# TOTAL fromHomG #-}
fromHomG :: HomG hom (C hom a) b -> hom a b
fromHomG x = x
