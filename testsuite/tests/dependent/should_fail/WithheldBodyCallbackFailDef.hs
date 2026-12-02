{-# LANGUAGE DependentTypes #-}
module WithheldBodyCallbackFailDef (secret, apply (..)) where

-- Body of secret is withheld (exported without (..)).
secret :: Bool -> Bool
secret x = x

apply :: (Bool -> Bool) -> Bool -> Bool
apply f x = f x
