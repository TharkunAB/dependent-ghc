{-# LANGUAGE DependentTypes #-}
{-# LANGUAGE RankNTypes #-}

-- Unpacking a non-recursive polymorphic function field from a higher-order
-- recursive subterm must not treat applications of that field as subterms.
module TotalityHoRecSoundnessFail where

data Nat = Zero | Succ Nat

data Sneaky = Leaf | MkSneaky (forall a. a -> a) (Nat -> Sneaky)

finite :: Sneaky
finite = MkSneaky (\x -> x) (\_ -> MkSneaky (\x -> x) (\_ -> Leaf))

{-# TOTAL loop #-}
loop :: Sneaky -> Nat
loop Leaf = Zero
loop s@(MkSneaky _ f) = case f Zero of
  Leaf             -> Zero
  MkSneaky idFun _ -> loop (idFun s)

{-# TOTAL loopLet #-}
loopLet :: Sneaky -> Nat
loopLet Leaf = Zero
loopLet s@(MkSneaky _ f) = case f Zero of
  Leaf             -> Zero
  MkSneaky idFun _ -> let r = idFun s in loopLet r
