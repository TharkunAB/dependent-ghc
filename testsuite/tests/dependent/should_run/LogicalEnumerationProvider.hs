{-# LANGUAGE DependentTypes #-}
module LogicalEnumerationProvider (Colour(..), isRed, isLess, acceptsBool) where

import GHC.TerminationMode (L)

data Colour = Red | Green | Blue

type Shade = Colour

isRed :: Shade %L -> Bool
isRed colour = case colour of
  Red -> True
  _ -> False

isLess :: Ordering %L -> Bool
isLess ordering = case ordering of
  LT -> True
  _ -> False

acceptsBool :: Bool %L -> Bool
acceptsBool b = b
