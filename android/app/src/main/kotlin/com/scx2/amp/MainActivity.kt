package com.scx2.amp

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import com.scx2.amp.ui.AmpApp
import com.scx2.amp.ui.Scx2Theme

class MainActivity : ComponentActivity() {

    private val viewModel: AmpViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            Scx2Theme {
                AmpApp(viewModel)
            }
        }
    }

    override fun onResume() {
        super.onResume()
        viewModel.refreshDevice()
    }

    override fun onPause() {
        viewModel.stopTuner()
        super.onPause()
    }
}
