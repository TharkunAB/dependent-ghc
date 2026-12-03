{-# LANGUAGE RequiredTypeArguments, ScopedTypeVariables, TemplateHaskell, TypeApplications #-}
module Main (main) where

import Type.Reflection (TypeRep, Typeable, typeRep)

rep :: forall a -> Typeable a => TypeRep a
rep a = typeRep @a

bare, grouped :: TypeRep (Int -> Bool)
bare = rep $([| Int -> Bool |])
grouped = rep $([| (Int -> Bool) |])

main :: IO ()
main = print (bare == grouped && bare == typeRep @(Int -> Bool))
