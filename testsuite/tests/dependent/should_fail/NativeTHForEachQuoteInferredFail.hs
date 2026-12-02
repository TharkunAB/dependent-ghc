{-# LANGUAGE DependentTypes, TemplateHaskell #-}
module NativeTHForEachQuoteInferredFail where

import Data.Proxy (Proxy (..))

quoted :: $([t| foreach {b :: Bool}. Proxy b -> Bool |])
quoted _ = True
