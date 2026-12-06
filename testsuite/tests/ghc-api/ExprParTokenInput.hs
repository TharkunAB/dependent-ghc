{-# LANGUAGE DependentTypes, RequiredTypeArguments, TemplateHaskell #-}
module ExprParTokenInput where

import Data.Kind (Type)
import Data.Proxy (Proxy(Proxy))
import Language.Haskell.TH (Exp(ConE, ParensE))

plain :: Bool
plain = (True)

appHead :: Bool
appHead = (id) False

generated :: Bool
generated = $(pure $ ParensE $ ConE 'True)

rta :: forall a -> Proxy a
rta _ = Proxy

typeArg :: Proxy (Maybe Int)
typeArg = rta (Maybe (Int))

patterns :: foreach (t :: Type) -> Bool
patterns t = case t of
  (Int) -> True
  type (Bool) -> True
  _ -> False
