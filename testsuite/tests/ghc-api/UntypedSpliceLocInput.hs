{-# LANGUAGE RequiredTypeArguments, TemplateHaskell #-}
module UntypedSpliceLocInput where

import Data.Proxy (Proxy(Proxy))
import Language.Haskell.TH (Exp(ConE), Type(ConT), Q)

rta :: forall a -> Proxy a
rta _ = Proxy

expSplice :: Bool
expSplice = $(pure (ConE 'True))

tySplice :: $(pure (ConT ''Bool))
tySplice = False

rtaSplice :: Proxy (Int -> Bool)
rtaSplice = rta $([| Int -> Bool |])

nestedExp :: Q Exp -> Q Exp
nestedExp q = [| $q |]

nestedTy :: Q Type -> Q Type
nestedTy q = [t| $q |]
