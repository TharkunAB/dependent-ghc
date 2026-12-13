{-# LANGUAGE CPP, DataKinds, DependentTypes, GADTs, ScopedTypeVariables #-}
module Main where

import Control.Exception (ErrorCall, displayException, evaluate, try)
import Data.Kind (Constraint, Type)
import Data.Proxy (Proxy(..))
import Data.Type.Equality ((:~:)(Refl))
import Provider

#if defined(WRONG)
proof :: forall (y :: Nat) (z :: Nat). Proxy y -> Proxy z -> app (konPair y z) Z :~: y
proof _ _ = Refl
#elif defined(DEMAND)
proof :: forall (y :: Nat). Proxy y -> observe (kon y) Z :~: True
proof _ = Refl
#elif defined(STRICT_CALLBACK)
proof :: forall (y :: Nat). Proxy y -> app (konStrict y) Z :~: Z
proof _ = Refl
#elif defined(SCOPE)
proof :: forall (y :: Nat). Proxy y -> (forall (z :: Nat). Proxy z -> app (kon z) Z :~: y)
proof _ _ = Refl
#elif defined(GIVEN)
proof :: forall (y :: Nat) (c :: Nat -> Constraint). c y => Proxy c -> Proxy y -> app (kon y) Z :~: y
proof _ _ = Refl
#elif defined(LEXICAL)
proof :: forall (y :: Type). Select y => Proxy y -> app (choose (Proxy @y)) Z :~: Z
proof _ = Refl
#else
#if !defined(WITHHELD_TWO)
one :: forall (y :: Nat). Proxy y -> app (kon y) Z :~: y
one _ = Refl

-- The callback captures y. Its argument x has a separate scope entry.
independent :: forall (y :: Nat) (x :: Nat). Proxy y -> Proxy x -> app (kon y) x :~: y
independent _ _ = Refl
#endif

#if !defined(WITHHELD_ONE)
two :: forall (y :: Nat) (z :: Nat). Proxy y -> Proxy z -> app (konPair y z) Z :~: z
two _ _ = Refl
#endif

#if defined(WITHHELD_ONE) || defined(WITHHELD_TWO)
main :: IO ()
main = pure ()
#else
lambda :: forall (y :: Nat). Proxy y -> app (\_ -> y) Z :~: y
lambda _ = Refl

lexicalTerm :: Select y => Proxy y -> Nat
lexicalTerm y = app (choose y) Z

main :: IO ()
main = case one (Proxy :: Proxy (S Z)) of
  Refl -> do
    print (app (kon (S Z)) (error "unused input"))
    result <- try (evaluate (observe (kon (error "callback demanded")) Z)) :: IO (Either ErrorCall Bool)
    case result of
      Left err | takeWhile (/= '\n') (displayException err) == "callback demanded" -> putStrLn "callback demanded"
      _ -> error "callback demand changed"
#endif
#endif
