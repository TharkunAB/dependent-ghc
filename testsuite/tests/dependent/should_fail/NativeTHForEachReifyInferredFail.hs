{-# LANGUAGE DependentTypes, TemplateHaskell #-}
module NativeTHForEachReifyInferredFail where

import Data.Proxy (Proxy (..))
import Language.Haskell.TH (Info (VarI), reify)

inferred :: foreach {b :: Bool}. Proxy b -> Bool
inferred _ = b

$(pure [])

reified :: $(do VarI _ ty _ <- reify 'inferred; pure ty)
reified _ = True
