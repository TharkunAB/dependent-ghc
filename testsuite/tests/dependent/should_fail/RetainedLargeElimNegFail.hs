{-# LANGUAGE AllowAmbiguousTypes, DependentTypes #-}

module RetainedLargeElimNegFail where

import Data.Type.Equality ((:~:) (Refl))
import RetainedLargeElimNegLib

checkDN :: forall (f :: DirectNeg -> Nat). bigDN (MkDN Z f) :~: Int
checkDN = Refl

checkMutA :: forall (f :: MutB -> Nat). bigMutA (MkMutA Z f) :~: Int
checkMutA = Refl

checkMutA2 :: forall (b :: MutB2). bigMutA2 (MkMutA2 Z b) :~: Int
checkMutA2 = Refl

checkNN :: forall (l :: Loop). bigNN (MkNN Z l) :~: Int
checkNN = Refl

checkInd :: forall (m :: Mid). bigInd (MkInd Z m) :~: Int
checkInd = Refl

checkBG :: bigBG (MkBG Z NGNil) :~: Int
checkBG = Refl
