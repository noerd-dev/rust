<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import NavigationButton from '../../components/layout/NavigationButton.vue'

const screen = useScreen()
</script>

<template>
    <NavigationButton :entry="screen.state.entry" />
</template>
