{-# LANGUAGE DependentTypes, NoListTuplePuns #-}
-- | Open calls of base functions in types. The interfaces of base have no
-- source tables, so GHC builds the tables from the Core in the interfaces.
-- See Note [Source tables of imported functions] in GHC.Tc.Gen.ImportedTable.
module ImportedSourceTables where

import Data.Type.Equality ((:~:) (..))

notInvolutive :: foreach (b :: Bool) -> not (not b) :~: b
notInvolutive False = Refl
notInvolutive True = Refl

andTrueL :: forall (b :: Bool). (True && b) :~: b
andTrueL = Refl

orFalseL :: forall (b :: Bool). (False || b) :~: b
orFalseL = Refl

fstPair :: forall a b (x :: a) (y :: b). fst (x, y) :~: x
fstPair = Refl

sndPair :: forall a b (x :: a) (y :: b). snd (x, y) :~: y
sndPair = Refl
