{-# LANGUAGE DependentTypes #-}
module Main (main) where

import GHC.TerminationMode (L)
import qualified LogicalEnumerationProvider as Paint

passColour :: Paint.Colour %L -> Bool
passColour colour = Paint.isRed (colour)

passOrder :: Ordering %L -> Bool
passOrder ordering = Paint.isLess ordering

ordinary :: Paint.Colour -> Bool
ordinary Paint.Red = True
ordinary _ = False

conditional :: Bool %L -> Bool
conditional b = Paint.isRed (if b then Paint.Red else Paint.Green)

main :: IO ()
main = print
  ( [Paint.isRed (Paint.Red), passColour Paint.Green, Paint.isRed Paint.Blue]
  , [passOrder LT, Paint.isLess EQ, passOrder GT]
  , map ordinary [Paint.Red, Paint.Green, Paint.Blue]
  , (Paint.paint True, Paint.roundTrip Paint.Blue, Paint.fromOrdinary Paint.Green, Paint.forward Paint.Red)
  , [Paint.acceptsPacket (Paint.Packet (Paint.Flags True False) False), Paint.fromBit True]
  , [conditional True, conditional False]
  )
