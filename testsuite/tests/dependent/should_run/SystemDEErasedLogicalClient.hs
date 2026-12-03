{-# LANGUAGE CPP, DataKinds, DependentTypes, ScopedTypeVariables, TypeApplications, TypeFamilies #-}
module Main (main) where

import Data.Proxy (Proxy(..))
import GHC.TerminationMode (L)
import qualified SystemDEErasedLogicalProvider as Paint

red :: Proxy 'Paint.Red
red = Paint.checked @'Paint.Red

forward :: forall (c %L :: Paint.Colour). Proxy c
forward = Paint.checked @c

green :: Proxy 'Paint.Green
green = forward @'Paint.Green

one :: Proxy ('Paint.Succ 'Paint.Zero)
one = Paint.successor @'Paint.Zero

two :: Proxy ('Paint.Succ ('Paint.Succ 'Paint.Zero))
two = Paint.checkedNat @('Paint.Succ ('Paint.Succ 'Paint.Zero))

forwardNat :: forall (n %L :: Paint.Nat). Proxy ('Paint.Succ n)
forwardNat = Paint.checkedNat @('Paint.Succ n)

forwarded :: Proxy ('Paint.Succ 'Paint.Zero)
forwarded = forwardNat @'Paint.Zero

afterConstructor :: (Proxy ('Paint.Succ 'Paint.Zero), Bool)
afterConstructor = Paint.checkedAfter True @('Paint.Succ 'Paint.Zero)

afterLexical :: forall (n %L :: Paint.Nat). Bool -> (Proxy ('Paint.Succ n), Bool)
afterLexical value = Paint.checkedAfter value @('Paint.Succ n)

#ifdef PROGRAMMATIC
wrong :: forall (c :: Paint.Colour). Proxy c
wrong = Paint.checked @c
#endif
#ifdef NO_ARGUMENT
wrong :: Proxy 'Paint.Red
wrong = Paint.checked
#endif
#ifdef WILDCARD
wrong :: Proxy 'Paint.Red
wrong = Paint.checked @_
#endif

#ifdef PROGRAMMATIC_TAIL
wrongNat :: forall (n :: Paint.Nat). Proxy ('Paint.Succ n)
wrongNat = Paint.checkedNat @('Paint.Succ n)
#endif
#ifdef NO_NAT_ARGUMENT
wrongNat :: Proxy ('Paint.Succ 'Paint.Zero)
wrongNat = Paint.checkedNat
#endif
#ifdef WILDCARD_TAIL
wrongNat :: Proxy ('Paint.Succ 'Paint.Zero)
wrongNat = Paint.checkedNat @('Paint.Succ _)
#endif
#ifdef FAMILY_TAIL
type family End :: Paint.Nat where
  End = 'Paint.Zero

wrongNat :: Proxy ('Paint.Succ 'Paint.Zero)
wrongNat = Paint.checkedNat @('Paint.Succ End)
#endif
#ifdef WRONG_TAIL_KIND
wrongNat :: Proxy ('Paint.Succ 'Paint.Zero)
wrongNat = Paint.checkedNat @('Paint.Succ 'Paint.Red)
#endif

#ifdef PROGRAMMATIC_AFTER
wrongAfter :: forall (n :: Paint.Nat). Bool -> (Proxy ('Paint.Succ n), Bool)
wrongAfter value = Paint.checkedAfter value @('Paint.Succ n)
#endif
#ifdef WILDCARD_AFTER
wrongAfter :: (Proxy 'Paint.Zero, Bool)
wrongAfter = Paint.checkedAfter True @_
#endif
#ifdef OMITTED_AFTER
wrongAfter :: (Proxy 'Paint.Zero, Bool)
wrongAfter = Paint.checkedAfter True
#endif
#ifdef PARTIAL_AFTER
observeZero :: (Proxy 'Paint.Zero, Bool) -> Bool
observeZero = snd

wrongAfter :: Bool
wrongAfter = observeZero (Paint.checkedAfter False)
#endif
#ifdef WRONG_AFTER_KIND
wrongAfter :: (Proxy 'Paint.Zero, Bool)
wrongAfter = Paint.checkedAfter True @'False
#endif

main :: IO ()
main = case (red, green, one, two, forwarded) of
  (Proxy, Proxy, Proxy, Proxy, Proxy) ->
    case fst (Paint.checkedAfter (error "unused input") @'Paint.Zero) of
      Proxy -> do
        putStrLn "imported red,green and Nat"
        print (snd afterConstructor, snd (afterLexical @'Paint.Zero False))
