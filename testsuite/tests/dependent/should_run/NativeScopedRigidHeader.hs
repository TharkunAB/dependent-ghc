{-# LANGUAGE DependentTypes, FlexibleContexts, NegativeLiterals, PolyKinds, RequiredTypeArguments #-}
module Main where

import Data.Proxy (Proxy(Proxy))
import GHC.Exts (withDict)
import NativeScopedRigidHeaderProvider

caller :: forall k (a :: k). Poly @k a Label => Proxy a -> (Bool, Bool, Bool)
caller p =
  ( pick Label @k @a p
  , case scoped @k @a (Proxy @a) of Tagged b -> b
  , case scoped (Proxy @a) of Tagged b -> b
  )

fromSuper :: forall k (a :: k). Super @k a => Proxy a -> (Bool, Bool)
fromSuper _ =
  ( case scoped @k @a (Proxy @a) of Tagged b -> b
  , case scoped (Proxy @a) of Tagged b -> b
  )

runBool :: Bool -> (Bool, Bool, Bool)
runBool b = withDict @(Poly @Bool True Label) (const b :: Proxy True -> Bool)
              (caller (Proxy @True))

runOrdering :: Bool -> (Bool, Bool, Bool)
runOrdering b = withDict @(Poly @Ordering LT Label) (const b :: Proxy LT -> Bool)
                  (caller (Proxy @LT))

main :: IO ()
main = do
  print (runBool False, runBool True, runOrdering False, runOrdering True)
  let positive :: Marked (7 :: Int)
      positive = direct @Bool @Int True
      negative :: Marked (-3 :: Int)
      negative = inherited @Bool @Int False
  case (positive, negative) of
    (Marked x, Marked y) -> print (x, y)
