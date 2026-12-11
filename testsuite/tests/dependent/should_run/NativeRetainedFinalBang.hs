{-# LANGUAGE BangPatterns, DependentTypes #-}
module Main where

import Control.Exception (SomeException, displayException, evaluate, try)
import Data.Kind (Type)
import Data.List (isInfixOf)
import Data.Type.Equality ((:~:)(Refl))

data Nat = Zero | Succ Nat
data Scope = Bounds Nat Nat
data Choice = A | B

type Wrapped :: Scope -> Type
data Wrapped scope where
  Wrap :: Choice -> Wrapped (Bounds d n)
  OnlyZero :: Wrapped (Bounds Zero n)
  Other :: Wrapped (Bounds d n)

ordinary :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) -> Bool -> e :~: e
ordinary _ (Wrap A) !flag = Refl
ordinary _ (Wrap _) _ = Refl
ordinary _ Other _ = Refl

ordinaryWild :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) -> Bool -> e :~: e
ordinaryWild _ (Wrap A) !_ = Refl
ordinaryWild _ (Wrap _) _ = Refl
ordinaryWild _ Other _ = Refl

retained :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) (flag :: Bool) -> (e :~: e, flag :~: flag)
retained _ (Wrap A) !flag = (Refl, Refl)
retained _ (Wrap _) _ = (Refl, Refl)
retained _ Other _ = (Refl, Refl)

retainedWild :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) (flag :: Bool) -> (e :~: e, flag :~: flag)
retainedWild _ (Wrap A) !_ = (Refl, Refl)
retainedWild _ (Wrap _) _ = (Refl, Refl)
retainedWild _ Other _ = (Refl, Refl)

leadingFirst :: Bool -> foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) -> e :~: e
leadingFirst !flag _ (Wrap A) = Refl
leadingFirst _ _ (Wrap _) = Refl
leadingFirst _ _ Other = Refl

retainedSecond :: foreach (d :: Nat) (flag :: Bool) (e :: Wrapped (Bounds (Succ d) Zero)) -> (e :~: e, flag :~: flag)
retainedSecond _ _ (Wrap A) = (Refl, Refl)
retainedSecond _ !flag (Wrap _) = (Refl, Refl)
retainedSecond _ _ Other = (Refl, Refl)

wildcardFallback :: foreach (d :: Nat) (e :: Wrapped (Bounds (Succ d) Zero)) -> Bool -> e :~: e
wildcardFallback _ (Wrap A) _ = Refl
wildcardFallback _ _ !_ = Refl

observe :: String -> a -> IO ()
observe tag expression = do
  result <- try (evaluate (expression `seq` ())) :: IO (Either SomeException ())
  case result of
    Right () -> putStrLn (tag ++ " returned")
    Left err | "bottom-flag" `isInfixOf` displayException err -> putStrLn (tag ++ " flag")
             | "bottom-scrutinee" `isInfixOf` displayException err -> putStrLn (tag ++ " scrutinee")
    Left err -> fail (tag ++ ": " ++ displayException err)

main :: IO ()
main = do
  let flag = error "bottom-flag" :: Bool
      scrutinee = error "bottom-scrutinee" :: Wrapped (Bounds (Succ Zero) Zero)
  observe "ordinary A" (ordinary Zero (Wrap A) flag)
  observe "ordinary B" (ordinary Zero (Wrap B) flag)
  observe "ordinary Other" (ordinary Zero Other True)
  observe "ordinary partial" (ordinary Zero scrutinee)
  observe "ordinary double bottom" (ordinary Zero scrutinee flag)
  observe "ordinary wildcard A" (ordinaryWild Zero (Wrap A) flag)
  observe "ordinary wildcard B" (ordinaryWild Zero (Wrap B) flag)
  observe "retained A" (retained Zero (Wrap A) flag)
  observe "retained B" (retained Zero (Wrap B) flag)
  observe "retained Other" (retained Zero Other True)
  observe "retained partial" (retained Zero scrutinee)
  observe "retained double bottom" (retained Zero scrutinee flag)
  observe "retained wildcard A" (retainedWild Zero (Wrap A) flag)
  observe "retained wildcard B" (retainedWild Zero (Wrap B) flag)
  observe "leading first B" (leadingFirst flag Zero (Wrap B))
  observe "leading first partial" (leadingFirst flag Zero)
  observe "retained second A" (retainedSecond Zero flag (Wrap A))
  observe "retained second B" (retainedSecond Zero flag (Wrap B))
  observe "retained second Other" (retainedSecond Zero flag Other)
  observe "fallback A" (wildcardFallback Zero (Wrap A) flag)
  observe "fallback B" (wildcardFallback Zero (Wrap B) flag)
  observe "fallback Other" (wildcardFallback Zero Other flag)
