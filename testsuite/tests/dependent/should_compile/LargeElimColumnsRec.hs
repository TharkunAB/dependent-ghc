{-# LANGUAGE DataKinds, DependentTypes, GADTs #-}
module LargeElimColumnsRec where

import Data.Kind (Type)
import Data.Type.Equality ((:~:) (Refl))

data Nat = Z | S Nat

route :: Nat -> Bool -> Type
route Z True = Int
route Z False = Bool
route (S n) b@True = route n b
route (S n) b@False = route n b

one :: route (S Z) False :~: Bool
one = Refl

two :: route (S (S Z)) True :~: Int
two = Refl

toggle :: Nat -> Bool -> Type
toggle Z True = Int
toggle Z False = Bool
toggle (S n) True = toggle n False
toggle (S n) False = toggle n True

toggleOne :: toggle (S Z) True :~: Bool
toggleOne = Refl

toggleTwo :: toggle (S (S Z)) True :~: Int
toggleTwo = Refl
