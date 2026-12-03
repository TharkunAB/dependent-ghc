{-# LANGUAGE CPP, DataKinds, DependentTypes, PolyKinds, RankNTypes #-}
{-# LANGUAGE ScopedTypeVariables, TypeApplications #-}
module Main (main) where

import Control.Exception (ErrorCall, displayException, evaluate, try)
import Data.Proxy (Proxy(..))
import GHC.TerminationMode (L, P)
import SystemDELogicalCallbacksProvider

ordinaryCallback :: forall (n %P :: Nat). Proxy n
ordinaryCallback = Proxy

main :: IO ()
main = do
  case ( atZero callback, atLexical @'Z callback
       , atSuccessor @('S 'Z) True callback, atProgrammatic ordinaryCallback ) of
    (Proxy, Proxy, Proxy, Proxy) -> print (ignoreCallback partial)
  demanded <- try (evaluate (atZero partial)) :: IO (Either ErrorCall (Proxy 'Z))
  case demanded of
    Left err | takeWhile (/= '\n') (displayException err) == "callback demanded" ->
      putStrLn "callback demanded"
    _ -> error "expected callback exception"

#if defined(PROGRAMMATIC_OPERAND)
bad :: forall (n %P :: Nat). (forall (m %L :: Nat). Proxy m) -> Proxy n
bad call = call @n
#elif defined(WILDCARD_OPERAND)
bad :: (forall (n %L :: Nat). Proxy n) -> Proxy 'Z
bad call = call @_
#elif defined(IMPLICIT_OPERAND)
bad :: (forall (n %L :: Nat). Proxy n) -> Proxy 'Z
bad call = call
#elif defined(PROGRAMMATIC_CALLBACK)
bad :: Proxy 'Z
bad = atZero ordinaryCallback
#elif defined(POLYMORPHIC_CALLBACK)
ordinary :: forall k (n :: k). Proxy n
ordinary = Proxy
bad :: Proxy 'Z
bad = atZero ordinary
#elif defined(DEEP_CALLBACK_TO_P)
bad :: (forall (n %P :: Nat). Proxy n) -> Proxy 'Z
bad = atZero
#elif defined(DEEP_CALLBACK_TO_L)
ordinary :: (forall (n %P :: Nat). Proxy n) -> Proxy 'Z
ordinary call = call @'Z
bad :: (forall (n %L :: Nat). Proxy n) -> Proxy 'Z
bad = ordinary
#endif
